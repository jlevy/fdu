---
type: is
id: is-01m8w2mvbq6xxs25jyb0vjbvb9
title: Switch the demo tooling to vidtk-cli from npm and remove vendor/vidtk
kind: chore
status: in_progress
priority: 2
version: 7
assignee: null
delegate: codex@spud10
labels:
  - demo
dependencies: []
child_order_hints:
  - is-01m8ywyzfhsen67ne0kfvtnxpf
  - is-01m8yz44jr4a14fdbv8x7g891h
hold: null
hold_until: null
created_at: 2026-12-02T19:10:34.358Z
updated_at: 2026-12-03T22:07:50.097Z
started_at: 2026-12-03T06:14:37.966Z
---
FDU builds the vidtk-cli package from the pinned vendor/vidtk submodule and runs the vidtk executable. Once the package has a verified public npm release and its CI is green, follow docs/project/guides/demo-videos.md#ending-the-transition. Pin "vidtk-cli": "<version>" in package.json, drop install-links, regenerate the lock, remove the submodule and the vendored/source fields of the vidtk-cli firstParty entry, and remove the vendored build and audit rules. Run make supply-chain npm-audit demo-check and make demo. Remove the completed transition section.

## Notes

Preparing exact vidtk-cli 0.2.0 registry migration in isolated draft PR #275 worktree at 75f7baf9. Root is publishing vidtk; do not fabricate lockfile integrity or run captures before the official release is available. Remove vendored build/submodule/audit integration while retaining first-party age-only exemption and all integrity/provenance gates. Published-package README recording is tracked separately as fdu-sbr4.
