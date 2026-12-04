---
type: is
id: is-01m90fhdvgy77vkqb3rmh13k9c
title: Package and audit the native structure worker across FDU distributions
kind: task
status: in_progress
priority: 1
version: 4
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels:
  - structure
dependencies: []
parent_id: is-01m90b4m10ygr27d3b4vjab2jg
child_order_hints:
  - is-01m90jxe5n9nc15jqe7s5j2kh5
hold: null
hold_until: null
created_at: 2026-12-04T12:12:51.438Z
updated_at: 2026-12-04T13:11:50.708Z
started_at: 2026-12-04T12:26:09.652Z
---
Build the real target-matched worker for the dedicated native CLI companion and the Python wheel and standalone sdist, with an explicit trusted provider path for Rust callers. A pinned maturin 1.14.1 OUT_DIR proof passed fresh wheel install, uvx and standalone sdist rebuild on arm64 macOS. Maturin still accepted a text file as worker under --auditwheel check. Require the companion separately, audit native type, architecture, platform linkage, deployment floor, executable mode and installation record, verify protocol identity, and execute a real bounded request on every advertised target. Include missing, invalid, wrong-target and identity-mismatch controls. No discovery or launch on ordinary requests.

## Notes

The nonshipping proof under explorations/code-structure/parser-packaging-proof passed with the existing real Ruff and Oxc release executables on arm64 macOS. Proof commit 9d14e606dd7d6086408dd87ceb8e46feb12e5c42 follows the corrected lower stack head fc1ab6f852187459750c34ad4597ccde36458d51. An offline tiny PyO3 build included target-matched executables, inspected all native members and complete wheel RECORD, and replayed valid source, syntax refusal and following valid source from fresh installs without restarting either worker. Import launched no worker. Twelve negative controls passed, including upward dylib linkage, unexpected native inventory, and installed text refusal before launch. Reviewer cases were reproduced on the old auditor and rejected after the fix. Python staging and retained evidence use the shared atomic helper; the parent owns two exact static-audit exceptions for the archive handle and Cargo OUT_DIR copy. Focused Ruff/format checks, atomic audit, and full supply-chain provenance passed (63 tests). Durable evidence is under fdu-native-frontends-overnight/real-parser-wheel-proof/report.md, replay-atomic/result.json and commit-validation.json; the latter maps all nine tested source digests to the commit. The worker did not push.

Keep this bead in progress. Ordinary FDU packaging/runtime remain unchanged. macOS deployment-floor execution and other platform artifacts, standalone real-parser sdist source closure/rebuild, native CLI delivery, explicit Rust provider wiring, and native protocol identity remain unqualified. Next integration should orchestrate a locked worker build before maturin using separate target/build directories and prove a standalone rebuild with the checkout and prebuilts unavailable. No large parser dependency rebuild was attempted in this bounded slice.
