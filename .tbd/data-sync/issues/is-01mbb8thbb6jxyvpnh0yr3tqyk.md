---
type: is
id: is-01mbb8thbb6jxyvpnh0yr3tqyk
title: "Decision 3: Supersede contributor draft PRs #517 and #518 via clean PRs #532 and #533 with Co-authored-by credit"
kind: task
status: closed
priority: 2
version: 4
spec_path: docs/project/specs/active/plan-2027-01-01-vanished-entries-and-now-reference.md
labels:
  - decision
dependencies: []
parent_id: is-01mba9kn4set8fkwt0t8k25dj2
review: null
review_changed_at: 2027-01-02T18:31:09.701Z
created_at: 2027-01-02T13:18:32.298Z
updated_at: 2027-01-02T18:31:09.701Z
closed_at: 2027-01-02T18:31:09.701Z
close_reason: "Confirmed Option A by maintainer: supersede #517/#518 with clean PRs #532/#533 carrying Co-authored-by attribution"
resolution: null
duplicate_of: null
---
Question: Should we merge clean PRs #532 and #533 (carrying Co-authored-by: Jhon-L-Smith on every commit and PR cross-links) and close #517/#518 with a thank-you note after merge, or force-push onto #517/#518?

Options:
A (Recommended / Tentative — prepared in PRs #532 and #533): Land clean PRs #532 and #533 directly (both fully reviewed and 21/21 CI green) and close #517/#518 after merge crediting @Jhon-L-Smith.
B: Rewrite and push onto the contributor branches #517/#518.

Tentative answer (under project policy decisions: tentative): Option A. Both fixes required full engine/surface redesigns beyond the original drafts; clean PRs with Co-authored-by attribution preserve credit and git history cleanly.

Accountable decider for final sign-off: Maintainer (jlevy).
