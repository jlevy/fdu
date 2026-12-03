# Demo Videos: Making, Checking, and the vidtk Transition

fdu’s demo videos, including the README’s, are made by
[vidtk](https://github.com/jlevy/vidtk), which began as this repository’s
`packages/cli-animate`. vidtk runs each scenario for real in a recorded terminal,
renders it frame by frame, and `vidtk verify` checks every picture change against the
recording. fdu keeps only its own adapter, in [`scripts/demo/`](../../../scripts/demo/):
the scenarios, whose headers say what each needs, and `commit-mtimes.py`, which dates a
demo tree from its Git history.

## Making and Checking a Demo

- `make demo-check` validates every scenario as `vidtk make` reads it, without running
  anything, and tests `commit-mtimes.py`. It is part of `make check` and CI.
- `make demo` builds the release binary, puts it first on `PATH`, and remakes the README
  demo, [`linux.yaml`](../../../scripts/demo/linux.yaml), into `DEMO_OUT` (`~/fdu-demo`
  by default). `DEMO_SCENARIO` picks another scenario.
  When running vidtk directly, put the release directory reported by Cargo first on
  `PATH` so the scenario uses the binary you just built.
  `make demo` verifies what it delivers;
  `node_modules/.bin/vidtk verify <cast> <master>` checks a take again, and
  `node_modules/.bin/vidtk doctor` checks the programs it drives (asciinema, ffmpeg, and
  Chrome).
- The release guide’s [demo video section](release-process.md#the-demo-video) says how a
  remade demo reaches the README and the release.

## The vidtk Transition

Until vidtk’s first npm release, fdu builds it from source.
This is a transition step, not the end state.

- `vendor/vidtk` is a Git submodule of `https://github.com/jlevy/vidtk.git`. Its
  committed revision selects the source fdu builds.
- `package.json` installs `vidtk-cli` from `file:vendor/vidtk`, and `.npmrc` sets
  `install-links`, so `npm ci` copies the build into `node_modules` as a registry
  install would, and `package-lock.json` records `vidtk-cli` and the same runtime
  dependencies the published package will have.
- The Makefile builds the submodule before installing: `npm ci --ignore-scripts` from
  vidtk’s own `package-lock.json`, then `npm run build`. It checks the submodule out if
  it is missing, and never resets one that is checked out.
  Changes to TypeScript sources rebuild the CLI. Changes to packaged files, including
  schemas, guides, and stage pages, refresh the installed copy.
  CI builds the submodule before running the demo checks.
- `supply-chain-policy.json` lists `vidtk-cli` under `firstParty` with `vendored` and
  `source`, and `make supply-chain` accepts a `file:` source only for such an entry
  whose submodule `.gitmodules` declares at that path and URL and whose checkout matches
  the staged gitlink. It then verifies the submodule’s own lockfile as strictly as fdu’s:
  integrity, tarball, and release age for every package.
  `make npm-audit` audits vidtk’s runtime dependencies; its development tools are
  installed only to build it, and their advisories are fixed in vidtk.

### The Working Loop

Test vidtk fixes in the submodule, then pin the reviewed upstream commit in fdu:

1. Make and test the fix in vidtk and merge its pull request in `jlevy/vidtk`.
2. In fdu, fetch that commit in `vendor/vidtk` and check it out there.
   Stage the pin with `git add vendor/vidtk` before validating it.
3. If the new package changes its bin entry, dependencies, or Node requirement, refresh
   fdu’s lock with
   `npm install --package-lock-only --ignore-scripts --save-dev vidtk-cli@file:vendor/vidtk`.
4. Run `make supply-chain demo-check npm-audit`, remake the affected demos with
   `make demo`, then commit the gitlink and any lockfile change together.

### Ending the Transition

Once vidtk is published to npm and its CI is green (bead `fdu-zt2x`):

1. Replace the `vidtk-cli` file dependency with `"vidtk-cli": "<version>"` in
   `package.json`. The installed command is still `vidtk`. Delete the `install-links`
   line from `.npmrc`, then run `npm install --package-lock-only --ignore-scripts`.
2. Remove the submodule (`git submodule deinit -f vendor/vidtk`, then
   `git rm vendor/vidtk`). Remove `vendored` and `source` from the `vidtk-cli` npm
   `firstParty` entry.
3. Remove the Makefile’s `VIDTK_DIR` rules and its vendored audit, and CI’s
   `submodules: true` and build steps.
4. Run `make supply-chain npm-audit demo-check` and `make demo`, and delete this
   section.

<!-- This document follows common-doc-guidelines.md.
See github.com/jlevy/practical-prose and review guidelines before editing.
-->
