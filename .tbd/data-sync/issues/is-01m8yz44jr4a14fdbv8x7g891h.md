---
type: is
id: is-01m8yz44jr4a14fdbv8x7g891h
title: Record the FDU README demo with published vidtk-cli and credit vidtk
kind: task
status: in_progress
priority: 2
version: 4
delegate: codex@spud10
labels: []
dependencies: []
parent_id: is-01m8w2mvbq6xxs25jyb0vjbvb9
hold: null
hold_until: null
created_at: 2026-12-03T22:06:44.310Z
updated_at: 2026-12-03T22:26:02.327Z
started_at: 2026-12-03T22:07:19.202Z
---
Record the real representative CPython views using the official vidtk-cli 0.2.0 package after publication, verify frame changes and README-scale legibility, retain local take/master/receipt evidence, and replace the legacy README GIF with a reasonably sized tracked WebP and an accurate caption crediting vidtk. Preserve existing media until the replacement is verified. No new publishing infrastructure or external media upload is required.

## Notes

Prepared compact 112-column CPython readme.yaml with filesystem metadata warm-up, cleared fdu cache, and explicit XDG_CACHE_HOME forwarding. Latest public FDU verified via gh release view: v0.7.0 (2026-12-02T07:23:57Z); downloaded macOS arm64 wheel matches both PyPI and GitHub sha256:f8090d9876de6b45323260aea2c194c3c707bc5a0236356f15c0df9904b8a6aa. Private installed FDU reports 0.7.0 and all 4 scenario commands succeed; evidence is saved under fdu/published-package-readme-0.2.0. Use that public FDU for the README and keep dev integration separate. Packed vidtk 0.2.0 dry-runs all 7 scenarios; helper 7/7, make release-test 403/403, locked docs-format/check pass. Wait for npm-live notification before final vidtk lock/install and capture; preserve legacy media until verified WebP is ready.
