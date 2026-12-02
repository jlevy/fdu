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
  `make demo` verifies what it delivers;
  `node_modules/.bin/vidtk verify <cast> <master>` checks a take again, and
  `node_modules/.bin/vidtk doctor` checks the programs it drives (asciinema, ffmpeg, and
  Chrome).
- The release guide’s [demo video section](release-process.md#the-demo-video) says how a
  remade demo reaches the README and the release.

## The vidtk Transition

Until vidtk’s first npm release, fdu builds it from source.
This is a transition step, not the end state.

- `vendor/vidtk` is a Git submodule of `https://github.com/jlevy/vidtk.git`, pinned to a
  commit on vidtk’s open pull-request stack.
  The pin moves to vidtk’s `main` once that stack merges.
- `package.json` depends on `file:vendor/vidtk`, and `.npmrc` sets `install-links`, so
  `npm ci` copies the build into `node_modules` as a registry install would, and
  `package-lock.json` records vidtk and the same runtime dependencies the published
  package will have.
- The Makefile builds the submodule before installing: `npm ci --ignore-scripts` from
  vidtk’s own `package-lock.json`, then `npm run build`. It checks the submodule out if
  it is missing, and never resets one that is checked out.
  CI does the same in the jobs that install npm packages.
- `supply-chain-policy.json` lists vidtk under `firstParty` with `vendored` and
  `source`, and `make supply-chain` accepts a `file:` source only for such an entry
  whose submodule `.gitmodules` declares at that path and URL. It then verifies the
  submodule’s own lockfile as strictly as fdu’s: integrity, tarball, and release age for
  every package. `make npm-audit` audits vidtk’s runtime dependencies; its development
  tools are installed only to build it, and their advisories are fixed in vidtk.

### The Working Loop

While the submodule is in place, keep fdu pinned to the newest commit of vidtk’s stack
that passes here, and fix vidtk where it lives:

1. Make the fix inside `vendor/vidtk`, on the branch of the vidtk pull request it
   belongs to, and build and test it there with vidtk’s own commands.
2. Commit it and push it to that pull request’s branch in `jlevy/vidtk`.
3. In fdu, move the pointer: `git -C vendor/vidtk checkout <commit>`, then
   `git add vendor/vidtk` and commit.
4. Run `make demo-check`, remake the demos that the fix touches with `make demo`, and
   check each take with `node_modules/.bin/vidtk verify`.

### Ending the Transition

Once vidtk is published to npm and its CI is green (bead `fdu-zt2x`):

1. Set `"vidtk": "<version>"` in `package.json`, delete the `install-links` line from
   `.npmrc`, and run `npm install --package-lock-only --ignore-scripts`.
2. Remove the submodule (`git submodule deinit -f vendor/vidtk`, then
   `git rm vendor/vidtk`), and delete `vendored` and `source` from vidtk’s `firstParty`
   entry.
3. Remove the Makefile’s `VIDTK_DIR` rules and its vendored audit, and CI’s
   `submodules: true` and build steps.
4. Run `make supply-chain npm-audit demo-check` and `make demo`, and delete this
   section.

<!-- This document follows common-doc-guidelines.md.
See github.com/jlevy/practical-prose and review guidelines before editing.
-->
