# hub

Makes one API of every emuforge emulator's compatibility database. How it
fits with the other repositories is in
[forge](https://github.com/emuforge/forge#how-it-fits-together), which has
the API's format (`src/api.rs`).

The API is at <https://emuforge.org/hub/api/v1/emulators.json>.

- **It finds the emulators.** A public repository named
  `<emulator>-compatibility` that has an `emulator.json` is one. There is no
  list to keep.
- **It keeps nothing.** Everything is made again from the databases each
  time: hourly, on a push here, and when the workflow is run by hand.
- **A bad database stops it.** What was published last stays until it is
  put right. A database's own check finds the same faults in a pull request.

## What it works out

- **How far a title gets** is the furthest any of its runs got. A run nobody
  watched never says more than `picture`, so it does not lower what an agent
  or a person reached.
- **A title broke** when its newest run lost its picture or ended early, and
  the run before it did not. Only runs of the same release, backend and
  kind of host are compared. It is a reason to run the title again, not a
  proof.

```
tools/fetch.sh emuforge databases
cargo run --release -- databases site
```

GPL-3.0-or-later (`COPYING`).
