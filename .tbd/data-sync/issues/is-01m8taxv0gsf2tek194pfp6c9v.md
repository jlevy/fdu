---
type: is
id: is-01m8taxv0gsf2tek194pfp6c9v
title: Release plan job compiles with rustc and no pinned toolchain, so rustup auto-installs it
kind: bug
status: open
priority: 3
version: 1
labels: []
dependencies: []
created_at: 2026-12-02T02:56:48.656Z
updated_at: 2026-12-02T02:56:48.656Z
---
The release workflow's `plan` job installs no Rust, but its last step,
`python -m unittest discover -s tests/release`, runs
`tests/release/test_build_version.py`'s
`test_only_a_repository_that_tracks_the_package_names_its_revision`, which compiles with
`rustc` from the checkout. The test skips only when `rustc` is missing, and the runner's
rustup provides one, so rustup auto-installs the toolchain rust-toolchain.toml pins
outside the SHA-pinned toolchain action. That is the same unbounded download that hung
main's supply-chain job in run 46795685677 (fdu-gc1v).

Evidence: release run 43318821657 (v0.6.0), plan job 131533818063, reports
`Ran 390 tests ... OK` with no skips, so the rustc test ran there.

fdu-gc1v sets RUSTUP_AUTO_INSTALL=0 on the plan job's supply-chain test step only,
because a job-wide refusal would fail this test rather than skip it. Fix options: install
the pinned toolchain with dtolnay/rust-toolchain before that step, as the build jobs do;
or run this test where the toolchain is installed and refuse auto-install job-wide.
