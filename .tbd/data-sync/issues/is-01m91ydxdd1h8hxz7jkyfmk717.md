---
type: is
id: is-01m91ydxdd1h8hxz7jkyfmk717
title: Decide TypeScript admission where independent parsers disagree
kind: task
status: in_progress
priority: 2
version: 4
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10.local
labels:
  - structure
dependencies: []
parent_id: is-01m91x82yak142kvm2qxvrecee
hold: null
hold_until: null
created_at: 2026-12-05T01:52:19.372Z
updated_at: 2026-12-05T03:38:19.322Z
started_at: 2026-12-05T01:54:43.412Z
---
FDU’s native Oxc 0.159 accepts minimized for-of let and for-in var definite-assignment binding declarations that TypeScript 5.9.3 rejects with syntactic diagnostics. Older npm Oxc 0.95 also rejects class rest parameter decorators accepted natively, in a separate version-drift lane fdu-fxsj. Preserve complete records and refusals per parser. Establish the advertised TypeScript grammar and document which oracle validates admission before claiming exactness for disputed constructs. Keep checker-only findings separate. Confirm with independent primary-tool evidence.

## Notes

#402 exact 7c852866 adds independent SWC result for the exact held-out syntax inputs. #403 adds version-matched npm Oxc alongside that and independent TypeScript. #404 fixes inherited class index rules while preserving 72 raw parser refusals in the expanded matrix as separate, including contextual index names; approved grammar still needs per-parser evidence and an explicit scope decision.

Verified #405 exact head 28272fd1, native run 47470474075 and checksummed archive 15911483034. On 20 targeted syntax admissions, TypeScript 5.9.3 agrees with SWC Next 0.7.0 on 19 and with both aligned/native Oxc 0.159.0 on 10. SWC and the compiler differ on the bare escaped constructor. The compiler and SWC both admit three free-function decorated-rest specimens rejected by both Oxc bindings. The compiler and SWC both refuse two definite loop bindings and four class index-keyword specimens admitted by both Oxc bindings. Astra is reviewing a compiler-defined syntax profile and the full-record candidate replay; the production backend decision remains open.
