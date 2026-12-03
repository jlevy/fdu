---
type: is
id: is-01m8w2mvbq6xxs25jyb0vjbvb9
title: Switch the demo tooling to vidtk-cli from npm and remove vendor/vidtk
kind: chore
status: closed
priority: 2
version: 10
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
review: null
created_at: 2026-12-02T19:10:34.358Z
updated_at: 2026-12-03T23:42:53.792Z
started_at: 2026-12-03T06:14:37.966Z
closed_at: 2026-12-03T23:42:53.788Z
close_reason: null
resolution: null
duplicate_of: null
---
FDU builds the vidtk-cli package from the pinned vendor/vidtk submodule and runs the vidtk executable. Once the package has a verified public npm release and its CI is green, follow docs/project/guides/demo-videos.md#ending-the-transition. Pin "vidtk-cli": "<version>" in package.json, drop install-links, regenerate the lock, remove the submodule and the vendored/source fields of the vidtk-cli firstParty entry, and remove the vendored build and audit rules. Run make supply-chain npm-audit demo-check and make demo. Remove the completed transition section.

## Notes

Implemented and staged in draft PR #275 worktree at 75f7baf9: exact official npm vidtk-cli 0.2.0, genuine registry URL/integrity in lock with no third-party version churn, removed gitlink/.gitmodules/vendored Makefile and CI build/audit steps, retained first-party age-only exemption and all provenance controls. Used native npm min-release-age=14 with exact vidtk-cli exclusion and only ambient BEFORE variables unset for the isolated resolver/install commands. Full make supply-chain passes: 66 tests plus 70 Cargo, 48 npm, 25 Python packages, 95 action uses and bootstrap pins. Fresh npm ci passes; audit signatures verifies 23 signatures and 7 attestations, zero vulnerabilities. make npm-audit demo-check, doctor, local dev make release, 403 release-helper tests, docs-format/check and portability pass. New public-release README recording tracked as fdu-sbr4. All 18 final files staged; no commit or push. Coordinator owns PR update and full hosted CI; leave open until delivery is verified.

Delivered in https://github.com/jlevy/fdu/pull/275 at 4ca4716f6febf1122ccf5331a6cd5095e183ae5c. All applicable hosted checks passed and the PR is ready for review.
