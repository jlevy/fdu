# Demo Videos: Making and Checking

fdu records terminal demos with [vidtk](https://github.com/jlevy/vidtk).
Its scenarios run real commands, render the recording frame by frame, and verify every
picture change against the take.
The exact `vidtk-cli` release in `package.json` and `package-lock.json` installs the
`vidtk` command; `npm ci --ignore-scripts` installs it without a source build.
Its first-party exemption waives release age only;
[supply-chain checks](../../../SUPPLY-CHAIN-SECURITY.md) still verify integrity and
publication provenance.

fdu keeps its scenarios and preparation helper in
[`scripts/demo/`](../../../scripts/demo/). Each scenario’s header names its inputs;
`commit-mtimes.py` dates a demo tree from its Git history.

## Making and Checking a Demo

- `make demo-check` validates every scenario as `vidtk make` reads it, without running
  commands, and tests `commit-mtimes.py`. It is part of `make check` and CI.
- `make demo` builds the release binary, puts it first on `PATH`, and records
  [`readme.yaml`](../../../scripts/demo/readme.yaml) into `DEMO_OUT` (`~/fdu-demo` by
  default), delivering MP4, GIF, and WebP. `DEMO_SCENARIO` selects another scenario.
  Set `FDU_DEMO_TREES` to the directory containing the scenario’s source tree.
  When running vidtk directly, put the release directory reported by Cargo first on
  `PATH` so the scenario uses the binary you just built.
- `make demo` verifies its output; `node_modules/.bin/vidtk verify <cast> <master>`
  checks a take again.
  `node_modules/.bin/vidtk doctor` checks asciinema, ffmpeg, and Chrome before a
  recording.
- The release guide’s [demo video section](release-process.md#the-demo-video) describes
  the separate workflow for an MP4 attached to an immutable release.

## The README Preview

PyPI uses the separate [Python README](../../../crates/fdu-py/README.md) as its package
description. That document has no demo image; publishing does not rewrite the root
README’s relative media links.

The compact README scenario shows directory usage, file types, code analysis, and a
cached repeat over CPython v3.12.12. Its 112-column terminal is intended to keep reports
readable at the README’s display width.
Setup warms filesystem metadata, then clears fdu’s own cache before filming.
The recording demonstrates reports and the cache; it makes no speed comparison or
benchmark claim.

For the README, use the latest public FDU release and record its exact version.
`make demo` tests a local development build separately.
Set `FDU_RELEASE` to the chosen published version, and `FDU_DEMO_TREES` and `DEMO_OUT`
to approved scratch locations.
Prepare the pinned source and an isolated FDU install, then record with the installed
vidtk package:

```shell
git clone --depth 1 --branch v3.12.12 https://github.com/python/cpython "$FDU_DEMO_TREES/cpython"
uv venv --python 3.12 "$DEMO_OUT/fdu-env"
uv pip install --python "$DEMO_OUT/fdu-env/bin/python" "fdu==$FDU_RELEASE"
"$DEMO_OUT/fdu-env/bin/fdu" --version
node_modules/.bin/vidtk --version
node_modules/.bin/vidtk doctor
PATH="$DEMO_OUT/fdu-env/bin:$PATH" node_modules/.bin/vidtk make scripts/demo/readme.yaml --out "$DEMO_OUT" --webp
```

Keep the cast, master, delivery files, and receipts outside the repository.
Record the FDU version and CPython commit with the evidence:

```shell
git -C "$FDU_DEMO_TREES/cpython" rev-parse HEAD
node_modules/.bin/vidtk verify "$DEMO_OUT/readme.cast" "$DEMO_OUT/readme.master.mp4"
```

Review the full animation at about 800 CSS pixels wide: headings, paths, numerical
columns, and language names must remain legible without zooming.
Check that every command succeeds, no report is clipped, and the delivered WebP has a
reasonable size for a tracked README preview.
Adjust the scenario or export settings and verify again if either check fails.

Only after those checks, copy `readme.webp` to `docs/media/fdu-demo.webp` and update the
README image and caption together.
The caption names the actual FDU version or preview commit, the CPython tag and commit,
and credits [vidtk](https://github.com/jlevy/vidtk).
Keep the existing preview and its caption unchanged until the replacement is ready.
The README uses WebP; `docs/media/fdu-demo.gif` remains the older Linux recording so
existing public links continue to work.
Keep its matching MP4 declaration unchanged unless the release video is also being
replaced. A README preview needs no upload or new hosting.
If it links to a full-resolution recording, that link must show the same take; changing
a release’s MP4 also requires its
[declaration and draft-release workflow](release-process.md#the-demo-video).

<!-- This document follows common-doc-guidelines.md.
See github.com/jlevy/practical-prose and review guidelines before editing.
-->
