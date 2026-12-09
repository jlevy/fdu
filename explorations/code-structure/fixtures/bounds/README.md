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
| `annotations.py` | `truncated` with reference record limit | The declaration still counts. The second `Alpha` occurrence updates the kept reference after `Gamma` cannot be retained. |
| `text.py` | `truncated` with either text limit | An intact declaration still counts. A three-byte doc limit falls inside a UTF-8 character, so the retained prefix must end before that character. |
| `nesting.py` | `capped` with indentation limit | A third indentation level exceeds the test limit. The tally includes the trusted module binding before that point. |
| `arrow-header.ts` | `capped` with pending-header limit | The arrow that determines the binding’s function kind lies beyond the look-ahead limit. The binding cannot become a function in the lower-bound tally. |
| `unclosed-string.py.in` | `unreliable` after lexical context is lost | Tokenization reaches EOF inside the string. The earlier function is trustworthy and the apparent second definition stays excluded. |
| `missing-closer.py.in` | `unreliable` without recovery | The open call suppresses dedents through EOF. A later column-zero `def` token provides no verified boundary. |
| `verified-dedent.py.in` | `unreliable` with candidate recovery | After a missing colon, tokenization emits a dedent to module scope before the later function. Forced scanner context loss at that malformed header would permit counting the earlier and recovered functions. |

Each case names its source.
The bounded cases each select one limit.
Other limits must stay high enough that they cannot intervene.
`indentation_levels` excludes the module level.
`pending_header_bytes` is measured from the first token of the tentative generic header.
This fixture starts the header at `<Parameter,>`.

`outcome` is the planned per-file result.
`tally` identifies which count to check and how to interpret it.
`trusted_prefix` checks only what was recognized before context was lost.
`trusted_regions` includes that prefix and the records after a verified recovery
boundary. Both precision names are internal fixture vocabulary.
`retained_names` and `retained_references` give the expected kept records for that
facet. `trusted_names` and `excluded_names` apply to the named tally facet.
The two text cases also require a valid UTF-8 prefix no longer than the named byte
limit. These fields describe internal test expectations.

The two recovery cases name a `forced_context_loss` line and a `recovery_boundary`
candidate line. They assume the future scanner has lost context at the named fault; they
do not claim that a missing colon makes the tokenizer lose context or that a scanner
detects an unclosed call before EOF. The tokenizer establishes the boundary
preconditions:

- The missing closer leaves an unmatched `(` and produces no subsequent `DEDENT`, ending
  in `TokenError`. The later declaration remains excluded.
- The missing colon is invalid Python grammar, but tokenizes completely with matched
  brackets and a `DEDENT` to indentation depth zero immediately before `def after`. The
  trusted prefix and recovered suffix each parse independently.
  `recovered_names` identifies the suffix records in the candidate tally.

Negative probes reject a dedent that leaves a declaration nested and a dedent after a
mismatched bracket. Python’s tokenizer can emit the latter because it tracks bracket
depth without validating bracket kinds.
These checks establish input facts, not production scanner recovery behavior.

From the checkout root, run the fixture checks used by `make python-check`:

```sh
make test-structure-fixtures
```

The tests check the input shapes and the expected counts against the source using
Python’s `ast` and `tokenize` and a byte-distance check for the TypeScript arrow.
The data stays `pending_production_scanner` until an implementation replays it.
Production recovery, per-dialect boundaries, chunk splits, and output parity belong in
that replay.

<!-- This document follows common-doc-guidelines.md.
See github.com/jlevy/practical-prose and review guidelines before editing.
-->
