---
type: is
id: is-01m98sjez11kvkth8az9eta46y
title: Restore cache and snapshot behavior found in fresh stack review
kind: bug
status: closed
priority: 2
version: 3
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10.local
labels: []
dependencies: []
parent_id: is-01m93nj7aynx7fwbb10yjawjf5
hold: null
hold_until: null
review: null
created_at: 2026-12-07T17:42:06.554Z
updated_at: 2026-12-07T22:41:34.206Z
started_at: 2026-12-07T17:45:16.065Z
closed_at: 2026-12-07T22:41:34.206Z
close_reason: "Stabilized in draft PR #485 (head 14ac3fba9, independent Review B APPROVE #issuecomment-7494006105 and round 2 #issuecomment-7494434288); added real-FS private-publication tests, Linux ext4 inode-reuse setup guard, least-privilege open_for_comparison, Windows ERROR_CANT_RESOLVE_FILENAME parity, and single-open ObservedFile verification; 21/21 non-RustSec CI green on #485 and 27/27 green on #487."
resolution: null
duplicate_of: null
---
Validate file kind before and after cache opens, report impossible sidecar counts as stale, preserve legacy storage when all writes exceed bounds, reject duplicate control paths, retain clear identity at deletion, and verify private capture publication. Include Windows reparse handling under fdu-vmhe.
