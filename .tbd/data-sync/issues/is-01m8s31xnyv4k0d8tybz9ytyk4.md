---
type: is
id: is-01m8s31xnyv4k0d8tybz9ytyk4
title: JavaScript and TypeScript structure scanner
kind: task
status: open
priority: 3
version: 2
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
labels:
  - structure
dependencies:
  - type: blocks
    target: is-01m8r2wr8mmtbk9qp4y1jqg7vy
parent_id: is-01m8q1vznwtwy1xk310k9zvt3f
created_at: 2026-12-01T15:19:59.420Z
updated_at: 2026-12-01T15:20:02.064Z
---
One scanner with a dialect flag for JavaScript, TypeScript, JSX, and TSX, in the framework from fdu-7osi, emitting the plan's entity model and relationships for those languages (classes, interfaces, type aliases, enums, namespaces, functions, arrow-function bindings, methods, constructors, fields, overloads folded, decorators, JSDoc; import, export-from, import(), require(); extends, implements, uses_type, calls). Hazards: JSX text and attributes, generic < against comparison, template literal nesting, regex against division, ASI, satisfies, abstract. Tier 1 fixtures under structure-project/javascript and structure-project/typescript with .entities goldens written first, including the shapes/ and app/ multi-file projects; accuracy through fdu-mxr2 on Node.js lib/, Preact, TypeScript src/compiler/, and Excalidraw, measured separately per language.
