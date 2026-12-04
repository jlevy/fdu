---
type: is
id: is-01m91c4py1w8excfd7qmx8pyfd
title: Qualify authored JavaScript class expression identities
kind: task
status: in_progress
priority: 1
version: 5
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels:
  - structure
dependencies: []
parent_id: is-01m9041n8ytqq3g1z21sbckgn6
hold: null
hold_until: null
created_at: 2026-12-04T20:32:43.456Z
updated_at: 2026-12-04T21:23:12.094Z
started_at: 2026-12-04T20:33:55.544Z
---
Compare written JavaScript and JSX class expressions, including their internal names, original source anchors and nearest existing declaration owner. Preserve the full expression census and distinguish an internal name from an enclosing binding. Keep current declaration and graph meanings. Require original positive witnesses and independent TypeScript/Oxc comparison with labelled adversarial controls.

## Notes

Implemented isolated native --class-expressions mode and independent TypeScript/Oxc occurrence projections in d21ae38b68827c16204af6ca55a11ce0790b3ba9, branch codex/native-js-class-expression-occurrences, based on 3ace12880a47f19fe5ed4fb7b12dead0664b4b65. Each authored class expression retains its complete original UTF-8 span, optional written internal-name anchor, separate immediate const/let/var identifier binding anchor, and nearest enclosing named function/class declaration anchor by AST containment. Anonymous expressions are retained; expressions, methods and anonymous declarations establish no owner. No graph admission, public CLI, or existing projection output changed.

Pinned Node v24.18.0, TypeScript5.9.3 and Oxc0.95.0 whole-original replay passed reference_exact for all945 files, with all source manifests unchanged: Metabrowser538 files/438 expressions/27 named/350 bindings/47 owners; ESLint392/12/11/0/0; Preact12/2/2/0/0; Node3/1/1/0/1. Total453 expressions (412 anonymous),41 names,350 bindings,48 owners. Sources were read from pinned Git blobs and identity-verified existing original caches without new staging. Preact lifecycle JSX originals contain two positive class-expression witnesses.

Five focused Node control groups pass: original byte anchors across BOM and LF/CRLF/CR variants and JS/JSX/MJS, internal/binding/enclosing same-name distinctions, anonymous and wrapped/assigned/heritage/JSX expressions, whole-source refusal, dropped/extra/reordered/wrong-anchor or owner/census mutation rejection, and missing/substituted/duplicate original inventory rejection. node --check for all changed JS modules, rustfmt --edition2024 --check, bash -n compare-corpora.sh, and git diff --check pass. Native API review checked installed Oxc0.159 AST/visitor definitions.

Native build, native controls, full native945 replay and make check remain pending CI because spud-ext2 is unavailable and the task prohibits local builds or installs. CI is wired to run shared three-way controls plus all four unchanged original cohorts. Existing arrow admission checks are reused independently by each reference; general parser early-error equivalence remains unqualified. No docs edited and no push performed; coordinator owns docs, GitHub and final closure.

Draft #372 (749ecf93) is above Python #371 in stack 357. The extraction reference and QA guide document the authored expression projection. Review A found and verified the fix to the workflow's oracle path filter and passed 15 additional reference controls. Native replay and Review B are pending.

PR #372 head 09ffd279 passed all 23 hosted checks plus two conditional skips, including native class expressions across all 945 originals. Astra correctness review verified the batched byte-offset optimization. Both reference adapters produced byte-identical results for all originals before and after, and the 8,000-expression pilot was under 90 ms per reference after the fix.
