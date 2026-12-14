#!/usr/bin/env bash
# Builds the hub's machine-readable release manifest of every emulator and the emuforge frontend:
#   tools/manifest.sh EMULATORS.JSON OUT.JSON
#
# Output is served at https://emuforge.org/hub/api/v1/manifest.json for emuforge/frontend's
# automatic core download/update system, mobile APK core bundling, and external frontend
# integrators (both forge-c and libretro).
#
# Needs gh, jq, and curl.
set -euo pipefail

emulators_json=${1:?emulators.json}
out_json=${2:?out.json}

# shellcheck disable=SC2016
query='query($owner: String!, $name: String!) {
  repository(owner: $owner, name: $name) {
    latestRelease { ...build }
    releases(first: 30, orderBy: {field: CREATED_AT, direction: DESC}) { nodes { ...build } }
  }
}
fragment build on Release {
  tagName
  createdAt
  isPrerelease
  isDraft
  releaseAssets(first: 100) {
    nodes {
      name
      downloadUrl
      size
    }
  }
}'

fetch_sums() {
  local sums_url=$1
  if [[ -z $sums_url || $sums_url == null ]]; then
    printf '{}\n'
    return 0
  fi
  local raw
  raw=$(curl -fsSL --proto '=https' --retry 3 "$sums_url" 2>/dev/null || true)
  if [[ -z $raw ]]; then
    printf '{}\n'
    return 0
  fi
  jq -Rn --arg text "$raw" '
    reduce ($text | split("\n")[]) as $line ({};
      if ($line | test("^[0-9a-fA-F]{64}[[:space:]]+")) then
        ($line | capture("^(?<hash>[0-9a-fA-F]{64})[[:space:]]+\\*?(?<file>.+)$")) as $m |
        .[$m.file] = ($m.hash | ascii_downcase)
      else . end
    )'
}

classify_channel() {
  local raw_channel=$1 is_frontend=$2 owner=$3 name=$4
  if [[ $raw_channel == null || -z $raw_channel ]]; then
    printf 'null\n'
    return 0
  fi
  local tag has_forge_c=false
  tag=$(jq -r '.tag' <<<"$raw_channel")
  if [[ $is_frontend != true && -n $tag && $tag != null ]]; then
    local cargo_toml
    cargo_toml=$(gh api graphql \
      -f query='query($owner: String!, $name: String!, $expr1: String!, $expr2: String!) {
        repository(owner: $owner, name: $name) {
          libretro: object(expression: $expr1) { ... on Blob { text } }
          core: object(expression: $expr2) { ... on Blob { text } }
        }
      }' \
      -f owner="$owner" \
      -f name="$name" \
      -f expr1="${tag}:apps/${name}-libretro/Cargo.toml" \
      -f expr2="${tag}:apps/${name}-core/Cargo.toml" \
      --jq '[.data.repository.libretro.text // "", .data.repository.core.text // ""] | join("\n")' \
      < /dev/null 2>/dev/null || true)
    if grep -q 'forge-c' <<<"$cargo_toml"; then
      has_forge_c=true
    fi
  fi
  local sums_url sums_json
  sums_url=$(jq -r '.assets[] | select(.name == "SHA256SUMS") | .downloadUrl' <<<"$raw_channel" | head -n1)
  sums_json=$(fetch_sums "$sums_url")
  jq -c --argjson sums "$sums_json" --argjson is_fe "$is_frontend" --argjson has_fc "$has_forge_c" '
    def platform_of($f):
      if ($f | contains("-x86_64-windows")) then "windows-x86_64"
      elif ($f | contains("-arm64-windows")) then "windows-arm64"
      elif ($f | contains("-universal-macos")) then "macos-universal"
      elif ($f | contains("-arm64-macos")) then "macos-arm64"
      elif ($f | contains("-x86_64-macos")) then "macos-x86_64"
      elif ($f | contains("-x86_64-linux-musl")) then "linux-x86_64-musl"
      elif ($f | contains("-arm64-linux-musl")) or ($f | contains("-aarch64-linux-musl")) then "linux-arm64-musl"
      elif ($f | contains("-x86_64-linux-")) then "linux-x86_64"
      elif ($f | contains("-arm64-linux-")) or ($f | contains("-aarch64-linux-")) then "linux-arm64"
      elif ($f | contains("-arm64-android")) then "android-arm64"
      elif ($f | contains("-arm64-ios")) then "ios-arm64"
      elif ($f | endswith("-wasm32.zip")) then "wasm32"
      else "other" end;

    def classify_asset($a):
      ($a.name) as $f |
      if ($f == "SHA256SUMS" or ($f | startswith("ci-report"))
          or ($f | endswith(".sha256")) or ($f | endswith(".sig"))
          or ($f | endswith(".idsig")) or ($f | endswith(".asc"))
          or ($f | endswith("-linux-lab.tar.gz"))
          or ($f | endswith("-linux-musl-lab.tar.gz"))) then empty
      else
        (if $is_fe then {kind: "frontend", capabilities: ["frontend"]}
         elif ($f | endswith("-core.zip")) then {kind: "core", capabilities: ["emuforge-c"]}
         elif ($f | endswith("-libretro.zip")) then
           {kind: "core", capabilities: (if $has_fc then ["emuforge-c", "libretro"] else ["libretro"] end)}
         elif ($f | endswith("-wasm32.zip")) then {kind: "wasm", capabilities: ["wasm"]}
         else {kind: "standalone", capabilities: ["standalone"]} end) as $meta |
        {
          file: $f,
          url: $a.downloadUrl,
          size: $a.size,
          kind: $meta.kind,
          capabilities: $meta.capabilities,
          platform: platform_of($f),
          sha256: ($sums[$f] // null)
        }
      end;

    {
      tag: .tag,
      date: .date,
      assets: [.assets[] | classify_asset(.)]
    }
  ' <<<"$raw_channel"
}

fetch_repo_channels() {
  local source=$1 is_frontend=$2
  local owner=${source%%/*} name=${source#*/}
  local raw stable_raw nightly_raw stable_json nightly_json
  raw=$(gh api graphql -f query="$query" -f owner="$owner" -f name="$name" < /dev/null)
  stable_raw=$(jq -c '
    .data.repository.latestRelease |
    if . == null then null
    else {tag: .tagName, date: .createdAt[:10], assets: .releaseAssets.nodes} end
  ' <<<"$raw")
  nightly_raw=$(jq -c '
    first(.data.repository.releases.nodes[] |
      select(.isPrerelease and (.isDraft | not) and (.releaseAssets.nodes | length > 0)) |
      {tag: .tagName, date: .createdAt[:10], assets: .releaseAssets.nodes}) // null
  ' <<<"$raw")
  stable_json=$(classify_channel "$stable_raw" "$is_frontend" "$owner" "$name")
  nightly_json=$(classify_channel "$nightly_raw" "$is_frontend" "$owner" "$name")
  jq -cn --argjson s "$stable_json" --argjson n "$nightly_json" '{stable: $s, nightly: $n}'
}

owner=$(jq -r '.[0].emulator.source // "emuforge/frontend"' "$emulators_json")
owner=${owner%%/*}

tmp_dir=$(mktemp -d)
trap 'rm -rf "$tmp_dir"' EXIT

fetch_repo_channels "$owner/frontend" true > "$tmp_dir/frontend.json"

jq -r '.[].emulator | [.id, .system, .system_name, .about, .source] | @tsv' "$emulators_json" |
while IFS=$'\t' read -r id system system_name about source; do
  [[ -n $id ]] || continue
  fetch_repo_channels "$source" false > "$tmp_dir/channels.json"
  jq -cn \
    --arg id "$id" \
    --arg system "$system" \
    --arg system_name "$system_name" \
    --arg about "$about" \
    --arg source "$source" \
    --slurpfile channels "$tmp_dir/channels.json" \
    '{id: $id, system: $system, system_name: $system_name, about: $about, source: $source, channels: $channels[0]}'
done | jq -s '.' > "$tmp_dir/emulators.json"

generated=$(date -u +"%Y-%m-%dT%H:%M:%SZ")
jq -n \
  --arg generated "$generated" \
  --arg fe_source "$owner/frontend" \
  --slurpfile fe_channels "$tmp_dir/frontend.json" \
  --slurpfile emulators "$tmp_dir/emulators.json" \
  '{
    schema: 1,
    generated: $generated,
    frontend: ({source: $fe_source} + $fe_channels[0]),
    emulators: $emulators[0]
  }' > "$out_json"

jq -r '.emulators[] | "\(.id): stable=\(.channels.stable.tag // "none") nightly=\(.channels.nightly.tag // "none")"' "$out_json"
