---
type: is
id: is-01m90jxe5n9nc15jqe7s5j2kh5
title: Prove standalone real-parser source-distribution rebuild
kind: task
status: in_progress
priority: 1
version: 3
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels:
  - structure
dependencies: []
parent_id: is-01m90fhdvgy77vkqb3rmh13k9c
hold: null
hold_until: null
created_at: 2026-12-04T13:11:50.708Z
updated_at: 2026-12-04T13:45:05.909Z
started_at: 2026-12-04T13:12:13.491Z
---
Build a nonshipping source-distribution proof at the pinned macOS wheel baseline. Package all real worker Cargo source and locked build inputs, rebuild into fresh dedicated target/build directories without prebuilts or original-checkout access, install the resulting wheel and replay both real parsers. Keep ordinary packaging unchanged. Stage and statically validate first; pace local disk or use an isolated hosted build. Record actual rebuilt inputs and remaining platform or deployment-floor gaps.

## Notes

Focused nonshipping proof committed locally as e835abeb756b18be5469a0536ad6300be07e85b7 on worker-source baseline 4ac45638490c2a2530ea0b9f9bd34cc5e56808fd. The source archive carries 70 hashed inputs in 72 members, including the real worker manifests, lockfile, all Rust modules and fixtures, supervisor, toolchain pin and private PEP 517 backend. All 69 copied inputs were mapped back to exact committed blobs; pyproject.toml is the recorded template transformation.

A source-only maturin 1.14.1 PEP 517 sdist build passed. A separate offline sandboxed rebuild compiled 142 worker Cargo artifacts with every fresh flag false, then the small PyO3 extension in a separate fresh target/build directory. Original checkouts, prepared source, old worker target and network were denied; denied-read controls passed. The wheel passed complete native/RECORD audit and eleven altered-wheel refusals. Fresh CPython 3.12 installation replayed both real Ruff/Oxc workers through valid source, syntax refusal and valid source again with exact declaration spans and one worker start. Final isolated runtime replay produced identical replies. Eight boundary controls, pinned Ruff/Flowmark, atomic audit, 63 supply-chain tests and full provenance passed. Ordinary FDU packaging/runtime are unchanged; full production make check and platform release gates were not run under this bounded proof scope.

Durable evidence: fdu-native-frontends-overnight/real-parser-sdist-proof/report.md, prepare-2/prepared.json, rebuild-1/result.json, commit-validation.json and static-validation.json. The build evidence remains pinned to 4ac45638 worker source and e835abeb proof code; it does not qualify later merged worker source. The parent integrated this into draft #328 and will schedule that later rebuild separately after checking external space.

Keep this bead in progress for independent exact-source and published-stack review. Remaining broader packaging work includes macOS minimum-floor execution, other platforms and target floors, full source-cache/bootstrap strategy, native CLI/provider delivery, protocol identity, and normal release integration. This agent did not push.
