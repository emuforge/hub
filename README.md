# hub

Makes one API of every emuforge emulator's compatibility database. How it
fits with the other repositories is in
[forge](https://github.com/emuforge/forge#how-it-fits-together), which has
the API's format (`src/api.rs`).

The API is documented at <https://emuforge.org/hub/>: every endpoint, a real example of each, and
every type, field by field. Programs read <https://emuforge.org/hub/api/v1/openapi.json>, and
`status.json` says when the data was made. Both, and the page, are made from forge's types
(`api::ENDPOINTS` and `api::openapi`, with forge's `schema` feature) each time the API is, so what
is described is what is served (`src/docs.rs`).

- **It finds the emulators.** A public repository named
  `<emulator>-compatibility` that has an `emulator.json` is one. There is no
  list to keep.
- **It keeps nothing.** Everything is made again from the databases each
  time: every 15 minutes, five before the site, on a push here, and when the
  workflow is run by hand.
- **A bad database stops it.** What was published last stays until it is
  put right. A database's own check finds the same faults in a pull request.

## What it works out

- **How far a title gets** is the furthest any of its runs got. Not every run
  measures its controls or has somebody who saw its game, so a later run
  that says less does not lower it. When a release broke, only its newest run
  counts, of that backend and kind of host.
- **A title's pictures** are of one release: the one that got furthest, or else the
  first one of the newest batch. Releases mostly look the same.
- **A title broke** when the newest run of any of its releases lost its picture
  or ended early, and the run before it did not. Only runs of the same release,
  backend and kind of host are compared, and another release that still runs
  does not hide it. It is a reason to run that release again, not a proof.

```
tools/fetch.sh emuforge databases
cargo run --release -- databases site
```

GPL-3.0-or-later (`COPYING`).
