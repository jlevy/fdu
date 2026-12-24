---
type: is
id: is-01maj4jswet1mm8tfc609f0a8z
title: "Handoff: Campaign 3 Tier 1 GitHub Stack #505 merge & release-readiness"
kind: task
status: closed
priority: 1
version: 2
spec_path: docs/project/guides/performance-tier-2-linux-handoff.md
definition:
  text: |
    # Agent Handoff — Performance Campaign 3 Tier 1 (GitHub Stack #505)

    - **Task:** Land formal GitHub Stack `#505` (8 stacked Draft PRs covering Campaign 3 Blocks 0–6 + Tier 2 Linux Handoff guide) into `main` once the maintainer grants explicit session merge confirmation (`github-merge: confirm-session`).
    - **Spec / Guide:** `docs/project/guides/performance-tier-2-linux-handoff.md` (Section 1) and `docs/project/guides/performance-loop-runbook.md` (`Current Pickup`).
    - **Beads (all synced):**
      - Parent epic: `fdu-mqii` (`in_progress`)
      - Merge task: `fdu-8cz0` (`open`, P1)
      - Completed Tier 1 children (closed with branch/PR/Stack `#505` recorded): `fdu-p7tw` (#496), `fdu-xgyv` (#497), `fdu-61hd` (#498), `fdu-6dhc` (#499), `fdu-rv4w` (#500), `fdu-pekz` (#501), `fdu-izwj` (#503), `fdu-8d8o` (#504)
      - Tier 2 execution epic: `fdu-plyw` (`open`, P1) — Phase A `fdu-39qp` (depends on `fdu-8cz0`), Phase B `fdu-z2h6` / `fdu-pxb7` / `fdu-iwmq`, Phase C `fdu-tzv3` / `fdu-6kvv` / `fdu-lz25` / `fdu-78q6` / `fdu-dmcv` / `fdu-pdne`, Phase D `fdu-qmnh`, warm sidecar closeout `fdu-j5jh`, macOS follow-ups `fdu-bkj2` / `fdu-9hdc`.
    - **Formal GitHub Stack:** Stack `#505` (verified via `gh api repos/jlevy/fdu/stacks?pull_request=<N>` for all 8 PRs), all 8 PRs currently `draft`, all 8 independently reviewed with PR comments, all 8 **21/21 CI green**:
      1. PR `#496`: `codex/perf-campaign-3-foundation` → `main` (`0ea0f9518`)
      2. PR `#497`: `codex/perf-block-1-render-snapshot` → `#496` (`20e8c8fe9`)
      3. PR `#498`: `codex/perf-block-2-cold-content` → `#497` (`a68f0b14d`)
      4. PR `#499`: `codex/perf-block-3-graph-extract` → `#498` (`120d2c7ab`)
      5. PR `#500`: `codex/perf-block-4-crc-cache-join` → `#499` (`23dfb6084`)
      6. PR `#501`: `codex/perf-block-5-index-memory` → `#500` (`60cbbf736`)
      7. PR `#503`: `codex/perf-block-6-walk-query-watch` → `#501` (`e423147cc`)
      8. PR `#504`: `codex/perf-tier-2-linux-handoff` → `#503` (top layer)
    - **Merge Procedure (`AGENTS.md` overrides default `gh-stack` rebase rules):**
      1. Require explicit maintainer confirmation in the conversation before merging (`github-merge: confirm-session`).
      2. Confirm the Two-Level Stack Assessment comment on PR `#504` has zero unresolved blockers and all 8 PRs remain 21/21 CI green.
      3. Mark PRs ready (`gh pr ready <N>`), then land bottom-up with merge commits (`gh stack merge <PR> --yes --merge`) — **never** run `gh stack sync` or `gh stack rebase`, and **never** force-push.
      4. If GitHub rewrites an upper layer after a lower layer merges, confirm its tree matches the gated commit (`git rev-parse <commit>^{tree}`) before merging.
      5. After all 8 PRs merge, close `fdu-8cz0` and this handoff bead, and run `tbd sync`.
  source: inline
labels:
  - handoff
  - performance
  - campaign-3
dependencies: []
parent_id: is-01mah6pkjhjrpks61d78xfdtrg
review: null
created_at: 2026-12-23T19:03:23.785Z
updated_at: 2026-12-24T18:59:33.043Z
closed_at: 2026-12-24T18:59:33.043Z
close_reason: "Shipped in fdu 0.8.1 (commit 49e64a57c, tag v0.8.1, Stack #505 #496-#511 + PRs #514/#515; verified on crates.io, PyPI, docs.rs, and GitHub Release)"
resolution: null
duplicate_of: null
---
Self-contained agent handoff for landing formal GitHub Stack #505 (PRs #496, #497, #498, #499, #500, #501, #503, #504) after explicit maintainer confirmation. Retrieve full handoff via tbd show <id> --definition.
