---
type: is
id: is-01m8w2y9x9b6h7dvbnfhpte9av
title: Count raw text inside nested JavaScript template literals correctly
kind: bug
status: in_progress
priority: 2
version: 4
spec_path: docs/project/research/research-2026-11-30-code-structure-and-semantic-indexes.md
delegate: claude-code@spud10
labels:
  - structure
dependencies: []
parent_id: is-01m8t6sxwt9ykj21bh33jqpqgc
hold: null
hold_until: null
created_at: 2026-12-02T19:15:44.166Z
updated_at: 2026-12-03T02:57:28.942Z
started_at: 2026-12-02T19:23:08.954Z
---
The full differential at fdu 7d479b834 exposed a wrong JavaScript count on a nested template in Metabrowser's pinned Mermaid source. At Metabrowser 0047ed0abd7037421d2295b3165a7b24de5b912f, src/metabrowser/static/vendor/mermaid/chunks/mermaid.esm.min/chunk-SVHOGJPR.mjs line 39 is inside the inner template's raw text. Oxc 0.95.0 parses it with zero errors and reports no JavaScript comment there.

Minimal valid JavaScript:

```js
const css = `${visible ? `
/* CSS payload */
` : ""}`;
```

Oxc reports the payload in a TemplateElement and no comments. Published fdu 0.7.0 returns 2 code, 1 comment, 0 blank. Expected 3 code, 0 comment, 0 blank. The released CLI also exhibits the same line classification on the pinned file.

The lexer treats a JavaScript backtick as a generic quoted string and closes on the opening backtick of the nested template. Track transition between template text and interpolation expressions, including nested interpolations, braces, real comments and regexes inside expressions, and chunk seams. Preserve ordinary JavaScript, TypeScript, shell and other quoting behavior. Add the minimal regression and adversarial split tests, version the code analyzer if results change, and rerun JavaScript corpus comparisons and the existing performance gates. Track with fdu-54v2. Evidence from https://github.com/jlevy/fdu/actions/runs/46946047698.

## Notes

Local isolated follow-up on codex/javascript-template-counting starts from f4832b90. The first regression fails against the existing scanner and passes after separating template text from its expressions. The experimental code fixes the actual pinned Mermaid line and matches Oxc on the six individually checked windows. Interpolation depth is capped at 256, with an experimental syntax_limit coverage outcome that omits the file's code metrics rather than returning an unreliable count. That coverage path still needs a full crate build and surface checks.

Independent review reproduced another valid JavaScript case, now preserved as a failing regression in the isolated worktree:

```js
const css = `${(() => { if (ready) {} /[{]/.test(value); return 1; })()}
/* CSS payload */
`;
```

The candidate reports 2 code and 1 comment. Expected 3 code because the payload is raw template text. After the control block closes, the existing slash rule permits division instead of a regex. The regex's brace then corrupts interpolation depth. Resolve statement-block versus expression-brace lexical goals before promoting this isolated candidate. Test both a regex after a statement block and division after an expression or object literal, then run chunk, cache, surface, and corpus checks. The experimental patch has not been pushed.

Isolated candidate a5365496 on codex/js-template-corpus-fix preserves the original checkout. The bounded production accumulator passes 21 scanner tests. At the four pinned Mermaid inputs, Oxc 0.95.0 gives code/comment/blank counts 321/18/0, 213/0/0, 129/6/0 and 10/4/0, and the candidate matches each partition. An unreleased function-declaration or labeled-block case followed by a regex inside template interpolation still returns 2 code and 1 comment where the parser gives 3 code and 0 comment. Keep the candidate isolated until lexical goals for these cases are decided and a whole-CLI, cache, wheel, and corpus rerun passes.
