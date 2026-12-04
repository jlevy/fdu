---
type: is
id: is-01m8s31xnyv4k0d8tybz9ytyk4
title: JavaScript and TypeScript structure scanner
kind: task
status: open
priority: 3
version: 9
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
labels:
  - structure
dependencies:
  - type: blocks
    target: is-01m8r2wr8mmtbk9qp4y1jqg7vy
  - type: blocks
    target: is-01m9041n8ytqq3g1z21sbckgn6
  - type: blocks
    target: is-01m9041npr2dnnm5zcq82rsccb
parent_id: is-01m8q1vznwtwy1xk310k9zvt3f
child_order_hints:
  - is-01m8z3h6jdt5rved6by8mnfgdh
  - is-01m8z65fbtyb1y9t6sw98g0tb8
  - is-01m8z7svhg70ed1pjdmn298d0b
  - is-01m8z9gts53w19yb2zg76yr5md
created_at: 2026-12-01T15:19:59.420Z
updated_at: 2026-12-04T08:52:00.851Z
---
Layer 6 of the plan (docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md). One scanner for JavaScript, TypeScript, JSX, and TSX in the framework from fdu-7osi, with the dialect taken from the final extension: .ts, .mts, and .cts are TypeScript, where <T>(x) is a type assertion; .tsx is TypeScript with elements; .js, .mjs, .cjs, and .jsx are JavaScript with elements allowed. Classification and fingerprints do not change. Emits the plan's entity model and relationships for these languages: classes, interfaces, type aliases, enums, namespaces, functions, bindings to arrow functions and function expressions, default-exported anonymous functions named default, methods, constructors, fields, overloads folded with a count, decorators, and JSDoc; import, export-from, import(), and require(); extends, implements, uses_type, and calls. The look-ahead buffer decides `const f = async <T,>(x: T): Promise<T> => ...` at its =>, folds overloads, and attaches decorators. Globals such as console.log are unresolved. Hazards: JSX text and attributes, generic < against comparison, template literal nesting, regex against division, ASI, satisfies, abstract. The counter lexes TS, TSX, and JSX as JavaScript today; fixing that moves code-sloc-v1, which the structure unit declares as an input, so it misses the structure set too. Tier 1 fixtures under structure-project/javascript and structure-project/typescript with .entities goldens written first, including the shapes/ and app/ multi-file projects; accuracy through fdu-mxr2 on Node.js lib/, Preact, TypeScript src/compiler/, and Excalidraw, measured separately per language.
