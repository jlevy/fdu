# Lean Native Syntax Acceptance

**Native execution is pending the first hosted run.** The Python preflight checks source
identity and handwritten expectations; it does not establish Lean acceptance.

The optional tier uses final Lean `4.36.0`, commit
`611c117bfaf7b7ae1cfcf246ce6fba31e8f509e9`. It checks four declaration/namespace names
from each existing `Lean.lean` and `LeanHazards.lean` fixture, plus four imports from
`MathlibDefsHeader.lean`. [cases.json](cases.json) pins the unchanged input bytes and
half-open name and command ranges.
The isolated modules use standard notation from the pinned release’s `Init` library.
The header is exactly bytes `[0, 345)` from
[the registered Mathlib source](https://github.com/leanprover-community/mathlib4/blob/90d586a3d82a9821cf9b5c784a2743cbe1f65b0f/Mathlib/GroupTheory/Congruence/Defs.lean).

From the repository root:

```bash
python3.12 -I -B explorations/code-structure/test_lean_native_oracle.py --check-fixtures
python3.12 -I -B explorations/code-structure/test_lean_native_oracle.py \
  --lean /path/to/verified/lean-4.36.0/bin/lean
```

The [path-filtered PR workflow](../../../../.github/workflows/lean-native.yml) runs the
repository provenance gate before downloading the final release registered in
`supply-chain-policy.json`. It checks the archive digest before extraction, uses hosted
temporary storage, and requires every native case to run.
The runner installs nothing and rejects a wrong Lean version/commit, changed name spans,
malformed Lean, and a body passed to header-only mode.

The adapter uses the pinned native
[header and module parsers](https://github.com/leanprover/lean4/blob/611c117bfaf7b7ae1cfcf246ce6fba31e8f509e9/src/Lean/Parser/Module.lean),
with
[newline normalization disabled](https://github.com/leanprover/lean4/blob/611c117bfaf7b7ae1cfcf246ce6fba31e8f509e9/src/Lean/Parser/Extension.lean#L462).
It reads original syntax-leaf byte positions and selects declaration/import syntax
nodes. It does not elaborate the inputs, register the fixture’s notation, expand macros,
load Mathlib imports, or compare FDU output.
Namespace command spans here are not namespace-wide entity spans.

Full Mathlib remains a separate pending task requiring its actual `v4.37.0-rc1`
toolchain, matching compiled imports, and interleaved parsing/elaboration.
These isolated checks make no full-file Mathlib, semantic-validity, corpus-accuracy,
Unicode/newline-generalization, or performance claim.

<!-- This document follows common-doc-guidelines.md.
See github.com/jlevy/practical-prose and review guidelines before editing.
-->
