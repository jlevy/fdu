---
type: is
id: is-01m92cmmhsj3zapr42g66xjtpe
title: Replay whole Python projects through the explicit production graph provider
kind: task
status: in_progress
priority: 1
version: 4
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10.local
labels:
  - structure
dependencies: []
parent_id: is-01m92b5wm1amhnh7vq3n33vfaw
child_order_hints:
  - is-01m92g272p2j0mjg7b39adr1bs
hold: null
hold_until: null
created_at: 2026-12-05T06:00:39.737Z
updated_at: 2026-12-05T07:00:30.421Z
started_at: 2026-12-05T06:02:58.487Z
---
Exercise the real pinned Ruff worker via the new PreparedCapture Python provider API across the existing 181 FDU and 269 Metabrowser original-source inventories. Compare complete ordered Python declarations, lexical owners and original byte ranges with CPython 3.12.13. Include metric-cache-ready, scope/refusal and changed-source controls, and carry exact build and replay provenance.

## Notes

Local proof branch codex/explicit-python-graph-corpus is clean at 2575ca435f64927d4df706d9ca079419e22dbe8b (tree ea52503734a6a534678137e908d23649f147fc20), after no-ff merges of exact production parents through #425 9486118d3904ca6c4a6a0959bd310661a9936a4e. Scoped proof commits dd1f62c2, ec4f85be, 3a2790c3, 60bf41d2 add a test-only caller-selected real Ruff adapter replay over PreparedCapture::prepare_python_graph, independent CPython 3.12.13 full ordered declaration comparison, typed refusal/applicability controls, and separate hosted workflow wiring. Existing private retained corpus receipts remain untouched.

Fresh final-head offline runs prove exact FDU 181/181 files and 3901/3901 declarations at original source f400fc843e329301ba5c3e252a4afa2762ec5427, and Metabrowser 269/269 files and 5745/5745 declarations at 0047ed0abd7037421d2295b3165a7b24de5b912f, in metadata and metric-cache-ready modes. All ordered kind/name/owner/start/end/name-range/header-end tuples, root/file keys, revision/snapshot identity and original bytes match. Metabrowser includes three empty sources and 24 zero-declaration files; FDU has eight zero-declaration files. Both projects retain ordinary metric answers. Seven controls pass per run: empty, syntax refusal, source-byte bound, retained-byte bound, changed source, unknown population, and non-Python. Raw per-file outcomes and full rows plus verified source SHA are retained without duplicate full source text.

Durable local evidence is on spud-ext3 under agent-evidence/fdu-exact-parity-01a234c4/explicit-python-graph-corpus/2575ca435f64927d4df706d9ca079419e22dbe8b, separate from earlier revision receipts. Summary SHA256: fdu.json 16f03ae5a133a92efa9d460d143010f2f567c9e86d6f7515ce4ca3282821f211; metabrowser.json 32955148579d979ee7b437d0fabcc91b872fb624a83f33f69b36fb1c3a9cb4fc. Exact Cargo artifact receipts bind the test reader and native parser, source tree/clean state and lockfiles. Reader SHA256 60fce33c870b43bc34e18916fd68216b5f2d584f6b4d354c655771a44bd65a3f; actual Ruff parser probe SHA256 10acdfc177f066c921c39384880c43ba490af54a5468a666b44ef0694c7dfe76. Earlier original qualification receipts live under probe-inputs and are independently pinned by each summary.

Validation passed: seven graph preparation tests, eleven retained declaration tests, one actual Ruff explicit-provider smoke, eight Python comparator boundary tests; offline locked no-default fdu-core all-target Clippy with warnings denied; rustfmt; pinned Ruff 0.16.1; git diff check; Rust module names (137), admission routing, atomic writes (355), and warning policy. The inherited directory-reader static failure was fixed upstream and the final parent passes. No full make check, cross-lint, hosted workflow or platform qualification was run here; root owns those and publication. No push. Keep in progress pending independent review and hosted receipt archival.
