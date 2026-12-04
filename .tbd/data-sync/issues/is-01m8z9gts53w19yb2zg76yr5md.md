---
type: is
id: is-01m8z9gts53w19yb2zg76yr5md
title: Qualify shared JavaScript template context and root lexical goals
kind: task
status: in_progress
priority: 2
version: 8
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels:
  - structure
dependencies: []
parent_id: is-01m8s31xnyv4k0d8tybz9ytyk4
child_order_hints:
  - is-01m8zbpm9xfg039ph0c1ygcsnk
hold: null
hold_until: null
created_at: 2026-12-04T01:08:26.020Z
updated_at: 2026-12-04T03:51:36.519Z
started_at: 2026-12-04T01:09:07.080Z
---
A local shared-classifier candidate handles bounded nested templates and confirmed replacement comment/string/regex context. The Rust harness passed 70 tests, including 13 and 32 native facts from pinned Oxc fixture projections. The four-line witness changes from four code lines to three code and one comment. Retain the candidate outside the published stack until it handles or fences root JSX and slash lexical goals, passes corpus/count/timing checks, and records the analyzer identity decision. Oxc reports zero templates for raw backticks in root JSX text and a regex after a block, while the existing root classifier can misidentify them.

## Notes

Local branch codex/javascript-shared-template-candidate at 27508563a902263b72b5f7ead1536fe99be22bdc. The shared Rust harness passed 70 tests and workspace Clippy flags. Two source witnesses replay 13 and 32 Oxc facts over fragmented input. The replaced comment-only line changes the fixture counts from four code, zero comments to three code, one comment. The candidate is not in stack #240.

Oxc reports zero templates in a root JSX element whose text contains backticks and in a backtick-containing regex just after a block. The current root lexical goals can still supply false quote starts for these cases. Subsequent work needs explicit JSX/slash fences or complete lexical handling, selected real-corpus comparisons, ordinary-path timing, and an analyzer identity review before a count change is eligible to merge.

Native draft #293 pins 42 facts over 108 variations. Astra found that the template candidate at 27508563 also exposes backticks in escaped root strings and treats division after keyword properties as a regex. For the narrow candidate, fail closed at unmasked root JSX or slash ambiguity and before unchecked root quote recovery. Keep a verified prefix, record why and where evidence stops, and preserve ordinary counting decisions. Broad JS/TS support requires fixture and corpus acceptance for additional root goals, or a reviewed change to the parser boundary. Neither candidate nor performance qualification is published.

The local observer now stops at a root angle, an unmasked slash in root code or a template field, unverified quote recovery, or an unterminated block comment. It discards the whole pending template and reports the original open-comment byte when needed. Astra found the field-slash and unterminated-comment gaps and approved the bounded fixes in 138df52a35d0c1071ec066c55576c6923942c990, rerunning 9 focused tests. The full focused harness passed 75 tests plus Clippy, Oxc checked 96 facts across 204 variants, and all 6,174 optimized counter answers were byte-identical when comparing the three local candidate revisions (output SHA-256 be8781cbb4f92a4cf40cf776bce34b0e653f602211ac3030dacde86bf5cb4df2). That equality isolates the observer fence. The earlier correction from four code lines to three code plus one comment remains a separate code-analyzer change.

The candidate remains local on codex/javascript-shared-template-candidate. Further work needs a validated lexical goal for more cases or a reviewed native-parser design, comparable real-corpus metrics and throughput, and the analyzer identity decision before the counting change can move forward.

The next local JS/TS slice at 6862c7c73bca1182a3958ee58f19f80b4d72d177 (base 012591807d3363acc9f301151cd2a9d0b616f7b3) admits a regexp only at the first significant token after a verified template replacement opener. The sink keeps the proof across verified trivia and consumes it at other tokens. Later and root slashes remain fenced. Oxc verified 29 new facts across 48 byte/dialect variants, for 125 facts across 252 variants in total. Astra independently reviewed all seven files and reran 11 focused tests with no findings. All 84 tests and Clippy passed; 6,180 optimized EmptySink results plus type size were byte-identical before and after this observer change, SHA-256 c459d5e9976da0bb30f425dcdf8016a37eba0109964f55a3625e8086f2155e85. This is still a local bounded observer result, separate from general JS/TS syntax, runtime admission, and the previous code count correction.

The pinned whole-source pass in #302 compared 538 Metabrowser JS files and 391 tbd TS files with Oxc 0.95.0. The local candidate 6862c7c73bca1182a3958ee58f19f80b4d72d177 matched 12,447 of 87,117 template spans with zero extra facts and 674 explicitly incomplete files. Root angles and slashes caused 660 of those incomplete results. Use these same snapshots to compare lexical goal changes, retaining 74,670 missing native facts as the starting denominator. The separate TS declaration prototype matched 785 of 1,491 native identities on the same tbd inputs. The project pass makes no native speed or general grammar claim.
