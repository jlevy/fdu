---
type: is
id: is-01m8qbdg4t3baejwn1a0g76sem
title: "Plan: code structure from fdu-owned scanners (design review)"
kind: task
status: in_progress
priority: 2
version: 10
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: claude-code@spud10
labels:
  - structure
dependencies:
  - type: blocks
    target: is-01m8q1w4q81cxzr1g2532p2ct0
parent_id: is-01m8q1vznwtwy1xk310k9zvt3f
hold: null
hold_until: null
created_at: 2026-11-30T23:07:38.507Z
updated_at: 2026-12-02T18:52:57.647Z
started_at: 2026-12-02T07:37:17.923Z
---
The plan is docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md, landed as a Draft by PR #229 (the base of stack 240). Close this bead when the external design review approves the plan, after its open questions are answered or deferred in the plan itself, in a small change of its own that marks the plan approved; #229 does not close it. Until then, layer 4 and above (from fdu-7osi) do not start; phase 1 work that needs nothing from the review (fdu-e1nf, fdu-l3eo, fdu-mla0, fdu-ew7q) may. The review waits on nothing else: the harness (fdu-mxr2) grades scanners that come after it, the cache work (fdu-mla0) is a prerequisite of fdu-7osi rather than of the review, and the semantic-join spikes (fdu-q4hv, fdu-3nno) no longer gate the schema, since the plan fixes the key, positions, and edge granularity from the scanners' own output (research recommendation 4 is superseded).

## Notes

After verified fdu 0.7.0 publication, prepared a design-only revision of #229 in local commit 02b8bc95 on codex/fdu-structure-design-review, based on f2ed075f. The plan specifies public type evolution, structure and code identity, cache payload and tally separation, bounded scanner recovery, row populations, shared Q16 node bounds, and execution, accuracy and performance gates. Independent review found no remaining high-severity issues in those contracts. Formatting, portability, relative links, graph example assertions, the pinned #244 differential self-test, and a published 0.7.0 regex-literal blank-line fixture passed. Maintainer decisions on caps, calls, the live Metabrowser route, and --analyze=all remain open. Do not start layer 4 until the design disposition is recorded.

The current draft is #229 at 2438d203. The staged scope records fixed scanner caps, imports/extends/implements/uses_type first, a separate follow-up for calls and Lean body references, explicit structure selection, and later live Metabrowser serving. The scope has been merged up through #247. The design disposition remains open.

Early syntax oracle probes supplied two concrete fixture requirements. CPython 3.12 covers a conditional relative import, a PEP 695 alias, a decorated async method with a Unicode name, true first-statement docstrings, a PEP 701 nested f-string, and a nested named definition. Oxc 0.95.0 parses two overload signatures plus their implementation and a generic TSX arrow with a JSX body. For the Unicode name its JavaScript-facing UTF-16 span is [159,165) and its UTF-8 span is [161,169). The oracle adapter must convert before comparing fdu spans. The TS parser rejects the TSX input. These are parser checks only, before scanner or oracle-harness implementation.

#244 at 4653e0ac confirmed the reported tbd blank is outside every Oxc TemplateLiteral and added the every-byte-split TypeScript regression and regular differential harness self-test. Published fdu 0.7.0 reports three code lines, zero comments and one blank in the same reduced fixture. The four-corpus work remains in fdu-54v2, which is already assigned.

#244 now ends at 7d479b83 and #247 at be576ed8. Real peer tests found that a pure bisection could skip a nearby reproducing window. The harness now checks the nearest eight starts before falling back to bisection. With scc 4.1.0 and tokei 14.0.0, the pinned tbd file resolves to quote-in-regex at line 142, and the four-file sample also confirms Rust doc-comment-markdown and both fdu and Metabrowser Python docstring-as-comment. The published 0.7.0 wheel and CLI agree on all three languages in the sample, and the cache check passes with and without ignoring. These spot checks leave the full branch build and four-corpus run open.

Metabrowser #1009 (step 0.2) passes CI and remains draft. Its conformance registry expresses provider semantics. The first semantic handoff is the fdu.report/14 row contract from #247: additive all/unignored metrics, separately pooled estimates, classification, and a bounded type mix with exact others. Send the contract and parity evidence once the FDU layer lands. The standalone graph is later.
