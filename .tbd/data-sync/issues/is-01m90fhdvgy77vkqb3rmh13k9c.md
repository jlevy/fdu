---
type: is
id: is-01m90fhdvgy77vkqb3rmh13k9c
title: Package and audit the native structure worker across FDU distributions
kind: task
status: in_progress
priority: 1
version: 2
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels:
  - structure
dependencies: []
parent_id: is-01m90b4m10ygr27d3b4vjab2jg
hold: null
hold_until: null
created_at: 2026-12-04T12:12:51.438Z
updated_at: 2026-12-04T12:26:09.653Z
started_at: 2026-12-04T12:26:09.652Z
---
Build the real target-matched worker for the dedicated native CLI companion and the Python wheel and standalone sdist, with an explicit trusted provider path for Rust callers. A pinned maturin 1.14.1 OUT_DIR proof passed fresh wheel install, uvx and standalone sdist rebuild on arm64 macOS. Maturin still accepted a text file as worker under --auditwheel check. Require the companion separately, audit native type, architecture, platform linkage, deployment floor, executable mode and installation record, verify protocol identity, and execute a real bounded request on every advertised target. Include missing, invalid, wrong-target and identity-mismatch controls. No discovery or launch on ordinary requests.
