---
type: is
id: is-01m8qbdg4t3baejwn1a0g76sem
title: "Plan: code structure from fdu-owned scanners (design review)"
kind: task
status: in_progress
priority: 2
version: 27
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: claude-code@spud10
labels:
  - structure
dependencies:
  - type: blocks
    target: is-01m8q1w4q81cxzr1g2532p2ct0
parent_id: is-01m8q1vznwtwy1xk310k9zvt3f
child_order_hints:
  - is-01m8wjvv7c6ynhdq35trbdcsj1
  - is-01m8wjvvmpwrbm2ak7xnbypgx1
  - is-01m8wjvw1ct3za8cgx4fsgpkaf
  - is-01m8wjvwdxhxh7rg4z405m2nmj
  - is-01m8wjvwttpvsjjf1gaf22vzvc
  - is-01m8wjvx8vxzpea1qwqshw0va4
  - is-01m8x2dkn8r92dm7yn5x75bhs6
  - is-01m8x2g7h1aav08jrmwqmhhwrk
  - is-01m8x2g7xndnecanw9j1yazjq7
  - is-01m90smrk1mn7vatd01at6h9by
hold: null
hold_until: null
created_at: 2026-11-30T23:07:38.507Z
updated_at: 2026-12-04T15:09:26.494Z
started_at: 2026-12-02T07:37:17.923Z
---
Approve the shared scanner framework after the independent design review. The draft and delivery map live in docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md.

The gate requires explicit disposition of framework-level shadowing, incomplete target evidence, analyzer input qualification, and producer ownership. Finish the API prerequisite, isolated TypeScript oracle comparison, four-language fixture expectations, and empty-sink performance evidence before freezing the framework. The dependency edges record those requirements. Mark the design approved in a separate small change.

Phase 1 work can land independently. The production scanner starts under fdu-7osi after this gate. The accuracy harness, shared graph capture and freshness, linker bounds, final wire delivery, and live Metabrowser retention have their own downstream dependencies in the delivery map.

## Notes

After verified fdu 0.7.0 publication, prepared a design-only revision of #229 in local commit 02b8bc95 on codex/fdu-structure-design-review, based on f2ed075f. The plan specifies public type evolution, structure and code identity, cache payload and tally separation, bounded scanner recovery, row populations, shared Q16 node bounds, and execution, accuracy and performance gates. Independent review found no remaining high-severity issues in those contracts. Formatting, portability, relative links, graph example assertions, the pinned #244 differential self-test, and a published 0.7.0 regex-literal blank-line fixture passed. Maintainer decisions on caps, calls, the live Metabrowser route, and --analyze=all remain open. Do not start layer 4 until the design disposition is recorded.

The current draft is #229 at 2438d203. The staged scope records fixed scanner caps, imports/extends/implements/uses_type first, a separate follow-up for calls and Lean body references, explicit structure selection, and later live Metabrowser serving. The scope has been merged up through #247. The design disposition remains open.

Early syntax oracle probes supplied two concrete fixture requirements. CPython 3.12 covers a conditional relative import, a PEP 695 alias, a decorated async method with a Unicode name, true first-statement docstrings, a PEP 701 nested f-string, and a nested named definition. Oxc 0.95.0 parses two overload signatures plus their implementation and a generic TSX arrow with a JSX body. For the Unicode name its JavaScript-facing UTF-16 span is [159,165) and its UTF-8 span is [161,169). The oracle adapter must convert before comparing fdu spans. The TS parser rejects the TSX input. These are parser checks only, before scanner or oracle-harness implementation.

#244 at 4653e0ac confirmed the reported tbd blank is outside every Oxc TemplateLiteral and added the every-byte-split TypeScript regression and regular differential harness self-test. Published fdu 0.7.0 reports three code lines, zero comments and one blank in the same reduced fixture. The four-corpus work remains in fdu-54v2, which is already assigned.

#244 now ends at 7d479b83 and #247 at be576ed8. Real peer tests found that a pure bisection could skip a nearby reproducing window. The harness now checks the nearest eight starts before falling back to bisection. With scc 4.1.0 and tokei 14.0.0, the pinned tbd file resolves to quote-in-regex at line 142, and the four-file sample also confirms Rust doc-comment-markdown and both fdu and Metabrowser Python docstring-as-comment. The published 0.7.0 wheel and CLI agree on all three languages in the sample, and the cache check passes with and without ignoring. These spot checks leave the full branch build and four-corpus run open.

Metabrowser #1009 (step 0.2) passes CI and remains draft. Its conformance registry expresses provider semantics. The first semantic handoff is the fdu.report/14 row contract from #247: additive all/unignored metrics, separately pooled estimates, classification, and a bounded type mix with exact others. Send the contract and parity evidence once the FDU layer lands. The standalone graph is later.

Hosted run https://github.com/jlevy/fdu/actions/runs/46946047698 built #244 at 7d479b834 and compared 14,266 tracked files with tokei 14.0.0 and 15.0.0 and scc 4.1.0. The wheel matched the CLI on 16 languages and all 40 cached outputs matched cold. The four provenance failures came from cache sharing between ignore modes. #244 at 5f35bff4 isolates those histories and adds verified modeline, heredoc, and nested-template peer attributions. The exact rerun is https://github.com/jlevy/fdu/actions/runs/46950524722. #247 includes that change at f4832b90. Current individual and stack guides resolve in Metabrowser.

For the pinned Metabrowser Mermaid windows, Oxc 0.95.0 confirms raw template text in chunk-CPAW7BRR.mjs:177, chunk-SVHOGJPR.mjs:39, and chunk-VLFMOWSA.mjs:34. It confirms actual block comments in chunk-CPAW7BRR.mjs:322 and mermaid.esm.min.mjs:11. Tokei disagrees with the verified FDU classifications at the first and third raw-text windows. scc disagrees with FDU at line 322, both peer tools do so at line 11, and FDU is wrong at chunk-SVHOGJPR.mjs:39. The three-line reduction in fdu-x189 also fails latest published 0.7.0. The oracle observations explain the reported line windows, without asserting every line in the affected files was audited.

The independent design readiness review found no new blocker within the plan once its gates are met. Layer 4 still needs the explicit design disposition, content API transition, and the TypeScript/oxc prototype. Before contract freeze, complete the cross-language fixture expectations, isolated empty-sink checks, and CPython storage measurements for the fixed caps. The planned deferred edge kinds and serving mode stay deferred.

Final hosted rerun 46950524722 on #244 at 5f35bff4 published its evidence. All 40 cache actions passed and the built wheel matched the CLI on all 16 fdu languages. fdu, tbd and Mathlib passed the harness comparisons after attribution. Metabrowser retains six comparison failures across comment/blank results and three peer binaries, all tied to four pinned Mermaid files. 75 of 84 language measures meet at least one peer's proposed margin. Regular CI is green for all five foundations, including #244 at 5f35bff4 and #247 at f4832b90. The prototype lexer change is isolated and still has a reviewed slash-after-block correctness issue (fdu-x189). Main merge authorization and the explicit scanner design disposition remain pending.

Expanded the published guided reviews for all five PRs in stack 240. The top PR #247 carries the separate 12-step whole-stack guide, and the five PR guides explain design rationale, the implementation boundaries, validation and open questions. The guides cover the exact PR comparisons and the full-corpus rerun at 46950524722. Metabrowser verified all 46 steps and their references. The design approval and scanner phase remain open.

PR #229 at 68ee6b33 adds the Decision Register. Tentative scope: fixed versioned scanner caps, four direct relationship kinds, explicit structure opt-in, and a shared graph for one-shot reports and retained Python indexes. Open decisions have evidence gates and tracking beads for contract approval, CPython/Mathlib caps and sidecar granularity, accuracy and CPU budget, Q16 and graph admission, link work and configuration support, and live opened-root serving. The row-metric questions remain in #247. Node 24 with oxc-parser 0.95.0 passed the reproducible TSX fixture, including the UTF-16 to UTF-8 span conversion, and rejected four deliberate mutations. This prepares the oracle side of the prototype gate. Keep this review bead open for explicit disposition and scanner comparison.

The stack now includes main through #253. The only manual merge resolution kept the new fdu-core quick start and placed the Lean SLOC mention under content analysis. The decision register is on #229 at e8c35fb0 and in the stack review at #247 at 8a063562. CI runs on all five PRs, and #239 and #241 also run the full path-independence workflows. Release and scanner disposition are independent.

Independent Astra max design passes are published in PR #229 review E and PR #247 review B. The graph schema roots, staged preset normalization and complete Windows path units were repaired in #247 and rechecked. Open before scanner work: shared row/export inventory keys and pin identity (fdu-02p2), explicit coverage and freshness (fdu-knnm), and deterministic producer ownership (fdu-jx8n), plus #229’s target resolution and evidence qualifications. The verified six-PR guide is carried by PR #247 in GitHub native stack 240.
