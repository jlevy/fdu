# Scanner Bounds Fixtures

`cases.json` records candidate expectations for the scanner plan’s
[bounds and recovery tests](../../../../docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md#testing-strategy).
The fixtures use deliberately small limits so reviewers can count the records and read
the source that crosses each threshold.
The limits are inputs for future internal tests.
The scanner plan keeps shipped limits fixed per scanner version.

| Source | Expected outcome | Why the case differs |
| --- | --- | --- |
| `identities.py` | `truncated` with symbol record limit | Three distinct names still count with space to keep only two records. |
| `identities.py` | `capped` with identity table limit | The same input gives a lower bound of two. Repeating `alpha` or the unadmitted `gamma` cannot add another name. |
| `annotations.py` | `truncated` with reference record limit | Two `Alpha` occurrences share one kept reference. `Gamma` contributes to the exact distinct count beyond the retained records. |
| `text.py` | `truncated` with either text limit | An intact declaration still counts. A three-byte doc limit falls inside a UTF-8 character, so the retained prefix must end before that character. |
| `nesting.py` | `capped` with indentation limit | A third indentation level exceeds the test limit. The tally includes the trusted module binding before that point. |
| `arrow-header.ts` | `capped` with pending-header limit | The arrow that determines the binding’s function kind lies beyond the look-ahead limit. The binding cannot become a function in the lower-bound tally. |
| `unclosed-string.py.in` | `unreliable` after lexical context is lost | Tokenization reaches EOF inside the string. The earlier function is trustworthy and the apparent second definition stays excluded. |

Each case names its source and selects one limit.
Other limits must stay high enough that they cannot intervene.
`indentation_levels` excludes the module level.
`pending_header_bytes` is measured from the first token of the tentative generic header.
This fixture starts the header at `<Parameter,>`.

`outcome` is the planned per-file result.
`tally` identifies which count to check and how to interpret it.
`trusted_prefix` checks only what was recognized before context was lost.
`retained_names` and `retained_references` give the expected kept records for that
facet. `trusted_names` and `excluded_names` apply to the named tally facet.
The two text cases also require a valid UTF-8 prefix no longer than the named byte
limit. These fields describe internal test expectations.

From the checkout root, run:

```sh
python3 -I -B explorations/code-structure/fixtures/bounds/test_bounds_fixtures.py
```

The tests check the input shapes and the expected counts against the source using
Python’s `ast` and `tokenize` and a byte-distance check for the TypeScript arrow.
The data stays `pending_production_scanner` until an implementation replays it.
Per-dialect recovery, chunk splits, and output parity belong in that replay.

<!-- This document follows common-doc-guidelines.md.
See github.com/jlevy/practical-prose and review guidelines before editing.
-->
