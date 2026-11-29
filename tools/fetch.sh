#!/usr/bin/env bash
# Fetches every emulator's database: fetch.sh ORG FOLDER
# A database is a public repository named <emulator>-compatibility with an
# emulator.json. Only its newest files are fetched. Needs gh and git.
set -euo pipefail
org=$1 folder=$2
mkdir -p "$folder"
gh api --paginate "orgs/$org/repos?type=public&per_page=100" \
  --jq '.[] | select(.archived | not) | .name | select(test("^[a-z0-9-]+-compatibility$"))' | while read -r name; do
  git clone -q --depth 1 --no-recurse-submodules "https://github.com/$org/$name.git" "$folder/$name"
  if [ -f "$folder/$name/emulator.json" ]; then
    echo "$name: $(git -C "$folder/$name" rev-parse --short HEAD)"
  else
    echo "$name: no emulator.json, left out"
  fi
done
