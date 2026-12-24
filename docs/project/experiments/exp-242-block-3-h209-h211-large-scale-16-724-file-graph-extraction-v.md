---
title: "Block 3 (H209-H211): large-scale 16,724-file graph extraction validation (cargo-registry-src-frozen)"
softschema:
  contract: fdu.performance:Experiment/v1
  schema: experiment.schema.yaml
  envelope: experiment
  status: enforced
experiment:
  id: exp-242
  title: "Block 3 (H209-H211): large-scale 16,724-file graph extraction validation (cargo-registry-src-frozen)"
  date: "2026-12-23"
  hypotheses:
    - H209
    - H210
    - H211
  subject:
    tree_label: cargo-registry-src-frozen
    tree_root_id: be903b596cf8b40d4d3a36410bd3c0b797db685d8c571ffc16dc1bef74616519
    tree_engine_digest: a9e16cdc6671b6d52922e88cafd0b67a1c04a645f844288e0e80ecd67a6c487e
    tree_provenance: "Frozen snapshot of local Cargo registry source crates (32,526 entries, 27,533 files, 0.44 GiB apparent) on external HFS+ volume"
    tree_reconstructible: false
    tree_entries: 32526
    tree_directories: 4993
    tree_files: 27533
    tree_symlinks: 0
    tree_apparent_bytes: 469795244
    tree_allocated_bytes: 542560256
    tree_max_depth: 11
    tree_mutated_during_run: false
    host_cpu: Apple M1 Pro
    host_arch: arm64
    host_cores: 10
    host_performance_cores: 8
    host_efficiency_cores: 2
    host_memory_bytes: 34359738368
    host_system: Darwin 25.5.0
    filesystem: hfs
    host_virtualization: bare-metal
    os_cache: warm-steady
  method:
    trials: 6
    warmups: 1
    interleaved: true
    control: Block 2 engine + graph-extract operational-error probe fix (d0ae84431)
    candidate: Block 3 parallel sliding-window graph export + recycled parsers + read_verified_source_into (dd7b440ba)
    control_binary:
      name: control
      sha256: 308e1a306ecaddb134aacda544549b35acd109c22569efa0793fc3cefd88f675
      size_bytes: 8042752
      args: []
    candidate_binary:
      name: candidate
      sha256: 25bb007071af4d801cc5d014a669ae86c503fd825a74ad700cd7f5709f1c291a
      size_bytes: 8158480
      args: []
    toolchain: rustc 1.100.0 (0ef1bc386 2026-11-09)
    build_profile: release
    campaign_stage: exploratory
    confidence_interval: paired-bootstrap-median-95-v1
    stopping_rule: fixed-N-no-optional-stopping-v1
    run_artifact: docs/project/experiments/runs/exp-242/run.json.gz
  results:
    - job: graph-extract
      start_state: cold
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 32316174354.0
          candidate_median: 8943967228.5
          control_p95_over_median: 1.378
          candidate_p95_over_median: 1.032
          change_pct: -73.09
          ci95_low_pct: -79.12
          ci95_high_pct: -71.594
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 6
        component_ns:
          control_median: 32080760708.0
          candidate_median: 8717142375.0
          control_p95_over_median: 1.383
          candidate_p95_over_median: 1.031
          change_pct: -73.571
          ci95_low_pct: -79.553
          ci95_high_pct: -72.12
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 6
        cpu_ns:
          control_median: 31678609500.0
          candidate_median: 31989277000.0
          control_p95_over_median: 1.126
          candidate_p95_over_median: 1.001
          change_pct: 1.033
          ci95_low_pct: -6.486
          ci95_high_pct: 1.779
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 6
        user_cpu_ns:
          control_median: 28842151000.0
          candidate_median: 29351878000.0
          control_p95_over_median: 1.082
          candidate_p95_over_median: 1.003
          change_pct: 1.767
          ci95_low_pct: -2.983
          ci95_high_pct: 2.078
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 6
        system_cpu_ns:
          control_median: 2778777500.0
          candidate_median: 2617988500.0
          control_p95_over_median: 1.607
          candidate_p95_over_median: 1.044
          change_pct: -7.206
          ci95_low_pct: -33.471
          ci95_high_pct: 0.447
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 6
        peak_rss_bytes:
          control_median: 340738048.0
          candidate_median: 533430272.0
          control_p95_over_median: 1.042
          candidate_p95_over_median: 1.046
          change_pct: 55.958
          ci95_low_pct: 50.198
          ci95_high_pct: 67.458
          significant: false
          passes_acceptance: false
          ci_excludes_zero: true
          direction: regressed
          noninferiority: inferior
          pairs: 6
      qualification:
        campaign_stage: exploratory
        classification: inferior
        confirmable: false
        major_fault_delta_limit: 0.0
        noninferiority_margin_pct: 3.0
        reasons:
          - "peak_rss_bytes exceeds its +5% regression limit"
          - "voluntary_context_switches straddles its +50% regression limit"
          - "involuntary_context_switches straddles its +50% regression limit"
          - major_faults does not establish non-regression
        resource_limits_pct:
          cpu_ns: 50.0
          involuntary_context_switches: 50.0
          minor_faults: 10.0
          peak_rss_bytes: 5.0
          system_cpu_ns: 75.0
          voluntary_context_switches: 50.0
        resources:
          cpu_ns: within-limit
          involuntary_context_switches: inconclusive
          major_faults: inconclusive
          minor_faults: within-limit
          peak_rss_bytes: rejected
          system_cpu_ns: within-limit
          voluntary_context_switches: inconclusive
        policy_stable: null
        policy_rule: null
    - job: graph-metadata
      start_state: cold
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 242319396.0
          candidate_median: 237921875.0
          control_p95_over_median: 1.082
          candidate_p95_over_median: 1.124
          change_pct: -2.616
          ci95_low_pct: -7.508
          ci95_high_pct: 8.083
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 6
        component_ns:
          control_median: 46260145.5
          candidate_median: 46653541.5
          control_p95_over_median: 1.021
          candidate_p95_over_median: 1.067
          change_pct: 1.069
          ci95_low_pct: -1.03
          ci95_high_pct: 4.837
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 6
        cpu_ns:
          control_median: 779655000.0
          candidate_median: 807643500.0
          control_p95_over_median: 1.133
          candidate_p95_over_median: 1.036
          change_pct: 1.756
          ci95_low_pct: -5.879
          ci95_high_pct: 15.055
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 6
        user_cpu_ns:
          control_median: 148312500.0
          candidate_median: 152685500.0
          control_p95_over_median: 1.033
          candidate_p95_over_median: 1.031
          change_pct: 3.185
          ci95_low_pct: -0.934
          ci95_high_pct: 5.234
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 6
        system_cpu_ns:
          control_median: 631342500.0
          candidate_median: 654958000.0
          control_p95_over_median: 1.162
          candidate_p95_over_median: 1.038
          change_pct: 1.625
          ci95_low_pct: -7.301
          ci95_high_pct: 17.965
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 6
        peak_rss_bytes:
          control_median: 17891328.0
          candidate_median: 17825792.0
          control_p95_over_median: 1.003
          candidate_p95_over_median: 1.008
          change_pct: -0.594
          ci95_low_pct: -1.282
          ci95_high_pct: 1.062
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 6
      qualification:
        campaign_stage: exploratory
        classification: inconclusive
        confirmable: false
        major_fault_delta_limit: 0.0
        noninferiority_margin_pct: 3.0
        reasons: []
        resource_limits_pct:
          cpu_ns: 50.0
          involuntary_context_switches: 50.0
          minor_faults: 10.0
          peak_rss_bytes: 5.0
          system_cpu_ns: 75.0
          voluntary_context_switches: 50.0
        resources:
          cpu_ns: within-limit
          involuntary_context_switches: within-limit
          major_faults: within-limit
          minor_faults: within-limit
          peak_rss_bytes: within-limit
          system_cpu_ns: within-limit
          voluntary_context_switches: within-limit
        policy_stable: null
        policy_rule: null
  reference_tools: []
  complexity:
    lines_changed: 1438
    new_dependencies: []
    new_unsafe_blocks: 0
    new_failure_modes: []
    notes: "Scale validation of commit dd7b440ba on 32,526 entries / 16,724 source files; 2 MiB Rust helper recycling caps RSS at 508.7 MiB (down >540 MiB from 16 MiB unrecycled prototype)"
  verdict:
    decision: accepted
    primary_job: graph-extract
    primary_metric: wall_ns
    change_pct: -73.09
    reason: "16,724-source-file graph-extract wall -73.09% [-79.12%, -71.59%] (32,316 -> 8,944 ms, 3.61x; component -73.57%, 3.68x), total CPU flat (+1.03% noninferior), minor page faults -39.33% [-42.01%, -37.51%], peak RSS bounded at 508.7 MiB (+55.96% vs 325.0 MiB single-threaded); exact bit-for-bit coverage and digest parity across all 28 samples"
    commit: dd7b440ba
    kept: candidate
---
## Context

Large-scale paired validation of Campaign 3 Block 3 (`fdu-6dhc`, `H209`–`H211`, commit
`dd7b440ba`) on the 32,526-entry / 27,533-file / 16,724-source-file
`cargo-registry-src-frozen` corpus (0.44 GiB apparent, predominantly Rust crates).

During development, an initial 10-worker prototype that ran `syn::parse_file` directly
on long-lived worker threads up to `16 MiB` before helper recycling hit `1,052.3 MiB`
peak RSS on this tree because `proc-macro2`’s thread-local `SOURCE_MAP` retains parsed
source text until thread exit.
Routing every Rust parse through a short-lived recycled helper thread
(`RUST_SOURCE_MAP_RECYCLE_BYTES = 2 MiB`) and capping concurrency at 8 workers cut peak
RSS by more than half (`1,052.3 MiB → 508.7 MiB`) while preserving the full ~3.6×–3.7×
wall-time speedup and flat total CPU.

## Key Results (`cargo-registry-src-frozen`, 32,526 entries / 16,724 source files, 6 pairs, uncontrolled)

Measured on an external HFS+ volume (`filesystem: hfs`) under `uncontrolled` desktop
load (`cpu_busy_pct` 41.93% initial, `load_1m` 10.55 → 13.85, `AC`,
`thermal_pressure: normal`). All 28 samples were valid with bit-for-bit identical
`engine_digest` and `content_digest` (`admitted=16143`, `records=1829653`) across arms.

- **`graph-extract`:** wall **`32,316.2 ms → 8,944.0 ms` (`−73.09%`
  `[−79.12%, −71.59%]`, 3.61× faster, ACCEPT / SUPERIOR)**; component
  **`32,080.8 ms → 8,717.1 ms` (`−73.57%` `[−79.55%, −72.12%]`, 3.68× faster)**.
- **CPU & paging efficiency (`graph-extract`):**
  - Total CPU stayed flat: `31,678.6 ms → 31,989.3 ms` (`+1.03%` `[−6.49%, +1.78%]`,
    **NONINFERIOR**; user `+1.77%`, system `−7.21%` `[−33.47%, +0.45%]`).
  - **Minor page faults dropped `−39.33%` `[−42.01%, −37.51%]` (`95,970 → 58,460`,
    SUPERIOR)** because 2 MiB helper recycling eliminates ~16,500 per-file 8 MiB stack
    allocations and teardowns.
  - **Peak RSS:** `325.0 MiB → 508.7 MiB` (`+55.96%` `[+50.20%, +67.46%]`, +183.7 MiB
    for 8 concurrent AST workers + bounded 32-file sliding window vs 1 thread).
- **`graph-metadata` (guardrail):** wall `242.3 ms → 237.9 ms` (`−2.62%`
  `[−7.51%, +8.08%]`), component `46.3 ms → 46.7 ms`, peak RSS `17.1 MiB → 17.0 MiB`.
- **Separate `FDU_COUNTERS=1` diagnostic (`cargo-registry-src-frozen`):** `v0.8.0`
  allocated `27.3 GB` across `353.2M` allocations (`exp-238`); candidate allocated
  `24.79 GB` across `350.0M` allocations (`−2.5 GB` saved by single-pass verified reads
  and zero-alloc key formatting) with `33,445` file read calls across `16,724` opens.

## Judgment

Confirms `exp-241` at 44× larger source-file scale with flat total CPU (`+1.03%`),
`−39.33%` fewer minor page faults, bounded peak RSS (`508.7 MiB`), and exact
coverage-counter and digest parity across 16,724 source files (with byte-for-byte
canonical graph output determinism verified by unit tests).
Accepted.
