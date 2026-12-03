---
type: is
id: is-01m8w2mvbq6xxs25jyb0vjbvb9
title: Switch the demo tooling to vidtk from npm and remove the vendor/vidtk submodule
kind: chore
status: in_progress
priority: 2
version: 2
delegate: codex@spud10
labels:
  - demo
dependencies: []
hold: null
hold_until: null
created_at: 2026-12-02T19:10:34.358Z
updated_at: 2026-12-03T06:14:37.967Z
started_at: 2026-12-03T06:14:37.966Z
---
fdu#249 vendors vidtk (github.com/jlevy/vidtk) as the vendor/vidtk submodule, built from source, until vidtk's first npm release. Once vidtk is published and its CI is green, end the transition as docs/project/guides/demo-videos.md#ending-the-transition lists: pin "vidtk": "<version>" in package.json and drop install-links from .npmrc; regenerate package-lock.json; remove the submodule and the vendored/source fields of vidtk's firstParty entry; remove the Makefile's VIDTK_DIR rules and vendored audit and CI's submodule checkouts and build steps; run make supply-chain npm-audit demo-check and make demo; delete the transition section.
