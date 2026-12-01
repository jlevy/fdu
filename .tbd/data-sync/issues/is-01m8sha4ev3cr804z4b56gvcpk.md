---
type: is
id: is-01m8sha4ev3cr804z4b56gvcpk
title: python-quality CI job restores a rust cache it does not use
kind: task
status: open
priority: 3
version: 1
labels: []
dependencies: []
created_at: 2026-12-01T19:29:08.571Z
updated_at: 2026-12-01T19:29:08.571Z
---
Post-merge check of #237: the python-quality job's pytest build of fdu-py took 78 s with a cache hit (job 142912261010) vs 70 s and 68 s without (142781989073, 142895780256). The uv/maturin release build (fat LTO) likely does not build into target/. Confirm where it builds; if the cache cannot help, drop rust-cache from this job (it restores ~47 MB for nothing), keeping the supply-chain checker consistent.
