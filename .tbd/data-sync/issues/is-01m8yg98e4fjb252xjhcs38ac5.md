---
type: is
id: is-01m8yg98e4fjb252xjhcs38ac5
title: Package the FDU row-metrics handoff for Metabrowser
kind: task
status: in_progress
priority: 2
version: 3
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels:
  - structure
dependencies: []
parent_id: is-01m8q1vznwtwy1xk310k9zvt3f
hold: null
hold_until: null
created_at: 2026-12-03T17:47:23.458Z
updated_at: 2026-12-03T18:08:40.781Z
started_at: 2026-12-03T18:08:35.658Z
---
Prepare a handoff after the FDU row-metrics layer (#247) lands. Include the fdu.report/14 row contract, a paired all/unignored example with separately pooled estimates, separate classification and exact others, and Rust/Python/CLI parity evidence tied to the landed ref. Compare it to the provider semantics exercised in Metabrowser #1009 (open draft at bf82342e, 13 passed and 2 skipped on 2026-12-03). Keep graph export and the opened-root content lifecycle on their existing downstream beads. The handoff is for the Metabrowser provider maintainers.

## Notes

Prepared an executable preview from the FDU stack at ba3fd2838. The scratch fixture is reproducible from four files:

- `.gitignore` contains `ignored.py` and a newline.
- `visible.py` contains `def visible():`, a newline, four spaces and `return 1`, then a newline.
- `ignored.py` contains `def ignored():`, a newline, four spaces and `return 2`, then a newline.
- `doc/guide.md` contains `# Example`, a blank line, and `A short paragraph with prose.` followed by a newline.

On the preview build, run `fdu <fixture> --cache off --view tree --analyze all --type-mix 1 --min-share 0% --format json`. Inspect the root tree row in `fdu.report/14`.

| Check | All | Unignored |
| --- | ---: | ---: |
| Files | 4 | 3 |
| Code lines | 4 | 2 |
| Pooled document words | 15 | 11 |

`visible.py` reports a Python file classification. The retained type is Python. Two omitted types account for two exact files in `others`, with null code lines and two unsupported files. With `--no-gitignore`, the unignored population stays null in measures, estimates and the type mix. These are checked CLI values from a draft. Re-run on the landed FDU reference and attach its Rust/Python/CLI parity before sending the packet. Provider conformance reference: https://github.com/jlevy/metabrowser/pull/1009. Live opened-root graphs remain in `fdu-77wc`.
