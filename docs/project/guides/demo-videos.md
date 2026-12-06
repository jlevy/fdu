# Demo Videos: Making and Checking

fdu’s demo videos, including the README’s, are recorded with
[vidtk](https://github.com/jlevy/vidtk).
Its scenarios run real commands in a recorded terminal, render them frame by frame, and
verify every picture change against the take.
The exact `vidtk-cli` release in `package.json` and `package-lock.json` installs the
`vidtk` command; `npm ci --ignore-scripts` installs it without a source build.
Its first-party exemption waives release age only;
[supply-chain checks](../../../SUPPLY-CHAIN-SECURITY.md) still verify integrity and
publication provenance.

fdu keeps only its own adapter in [`scripts/demo/`](../../../scripts/demo/): the
scenarios, whose headers say what each needs, and `commit-mtimes.py`, which dates a demo
tree from its Git history.

## Making and Checking a Demo

- `make demo-check` validates every scenario as `vidtk make` reads it, without running
  anything, and tests `commit-mtimes.py`. It is part of `make check` and CI.
- `make demo` builds the release binary, puts it first on `PATH`, and remakes the README
  demo, [`linux.yaml`](../../../scripts/demo/linux.yaml), into `DEMO_OUT` (`~/fdu-demo`
  by default), delivering MP4, GIF, and WebP. `DEMO_SCENARIO` picks another scenario.
  Set `FDU_DEMO_TREES` to the directory holding the scenario’s source tree (on an
  internal disk for `linux.yaml`). When running vidtk directly, put the release
  directory reported by Cargo (or an isolated install of a published release) first on
  `PATH` so the scenario uses the intended binary.
  If you isolate a published release in a virtualenv with `uv pip install`, pass
  `--no-build` so pip installs a verified wheel rather than falling back to a source
  build, and pass a temporary `XDG_CACHE_HOME` if you want to avoid clearing your own
  fdu cache during `setup`.
- `make demo` verifies what it delivers;
  `node_modules/.bin/vidtk verify <cast> <master>` checks a take again, and
  `node_modules/.bin/vidtk doctor` checks the programs it drives (asciinema, ffmpeg, and
  Chrome).
- Keep casts, masters, delivery files, and receipts outside the repository.
  Review the rendered WebP at the README’s display width before replacing
  `docs/media/fdu-demo.webp`. The release guide’s
  [demo video section](release-process.md#the-demo-video) says how a remade demo reaches
  the README and the release.

<!-- This document follows common-doc-guidelines.md.
See github.com/jlevy/practical-prose and review guidelines before editing.
-->
