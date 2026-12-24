---
title: "Block 6 (H222): shared multi-root worker pool and inline single-worker walk across 520 crate roots (cargo-crates-520-frozen)"
softschema:
  contract: fdu.performance:Experiment/v1
  schema: experiment.schema.yaml
  envelope: experiment
  status: enforced
experiment:
  id: exp-248
  title: "Block 6 (H222): shared multi-root worker pool and inline single-worker walk across 520 crate roots (cargo-crates-520-frozen)"
  date: "2026-12-23"
  hypotheses:
    - H222
    - H221
  subject:
    tree_label: cargo-crates-520-frozen
    tree_root_id: c4c50c270d227afea9da3b9f578add1fd42beb4fcc373a4df7e099b2e7c86b03
    tree_engine_digest: 6e2d357b55a38425ac31f59fee57620df9475ec3058f4bc035e54570cb45c6a6
    tree_provenance: "Frozen copy of 520 Cargo registry crate directories (32,522 entries, 4,991 subdirectories, 27,531 files, excluding .DS_Store) on external HFS+ storage; verified unchanged across all 48 timed samples."
    tree_reconstructible: false
    tree_entries: 32523
    tree_directories: 4992
    tree_files: 27531
    tree_symlinks: 0
    tree_apparent_bytes: 469782948
    tree_allocated_bytes: 542543872
    tree_max_depth: 10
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
    trials: 12
    warmups: 3
    interleaved: true
    control: Block 5 reviewed engine (60cbbf736)
    candidate: Block 6 shared bounded multi-root worker pool + inline single-worker walk (93bd69e5a)
    control_binary:
      name: control
      sha256: fdb1a5757f1337f660acefe21d7f8d39e241cb4e1fc391d9ed3816c193235aad
      size_bytes: 8508544
      args:
        - "--child-roots"
    candidate_binary:
      name: candidate
      sha256: 662bfcc454f84642a7f7d399d6d88e60cb343b0967c9105d0174b0ba4a59ac7a
      size_bytes: 8591168
      args:
        - "--child-roots"
    toolchain: rustc 1.100.0 (0ef1bc386 2026-11-09)
    build_profile: release
    campaign_stage: exploratory
    confidence_interval: paired-bootstrap-median-95-v1
    stopping_rule: fixed-N-no-optional-stopping-v1
    run_artifact: docs/project/experiments/runs/exp-248/run.json.gz
  results:
    - job: roots-default-tree
      start_state: cold
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 327883812.5
          candidate_median: 152281521.0
          control_p95_over_median: 1.161
          candidate_p95_over_median: 1.471
          change_pct: -52.115
          ci95_low_pct: -54.756
          ci95_high_pct: -43.544
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 12
        component_ns:
          control_median: 315078229.0
          candidate_median: 143139354.5
          control_p95_over_median: 1.171
          candidate_p95_over_median: 1.379
          change_pct: -53.536
          ci95_low_pct: -55.378
          ci95_high_pct: -47.149
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 12
        cpu_ns:
          control_median: 777618000.0
          candidate_median: 703918000.0
          control_p95_over_median: 1.037
          candidate_p95_over_median: 1.479
          change_pct: -7.594
          ci95_low_pct: -10.001
          ci95_high_pct: 2.511
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 12
        user_cpu_ns:
          control_median: 105566000.0
          candidate_median: 54169000.0
          control_p95_over_median: 1.021
          candidate_p95_over_median: 1.024
          change_pct: -48.684
          ci95_low_pct: -49.235
          ci95_high_pct: -47.469
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 12
        system_cpu_ns:
          control_median: 670366000.0
          candidate_median: 649323000.0
          control_p95_over_median: 1.051
          candidate_p95_over_median: 1.523
          change_pct: -1.174
          ci95_low_pct: -3.776
          ci95_high_pct: 10.967
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 12
        peak_rss_bytes:
          control_median: 22265856.0
          candidate_median: 22757376.0
          control_p95_over_median: 1.005
          candidate_p95_over_median: 1.004
          change_pct: 2.054
          ci95_low_pct: 0.992
          ci95_high_pct: 3.08
          significant: false
          passes_acceptance: false
          ci_excludes_zero: true
          direction: regressed
          noninferiority: inconclusive
          pairs: 12
      qualification:
        campaign_stage: exploratory
        classification: superior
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
    - job: roots-summary
      start_state: cold
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 305498396.0
          candidate_median: 137204625.0
          control_p95_over_median: 1.041
          candidate_p95_over_median: 1.074
          change_pct: -54.667
          ci95_low_pct: -55.531
          ci95_high_pct: -54.256
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 12
        component_ns:
          control_median: 296459479.0
          candidate_median: 128524166.5
          control_p95_over_median: 1.041
          candidate_p95_over_median: 1.08
          change_pct: -56.279
          ci95_low_pct: -57.075
          ci95_high_pct: -55.75
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 12
        cpu_ns:
          control_median: 736118000.0
          candidate_median: 687779500.0
          control_p95_over_median: 1.045
          candidate_p95_over_median: 1.073
          change_pct: -5.55
          ci95_low_pct: -8.385
          ci95_high_pct: -4.047
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 12
        user_cpu_ns:
          control_median: 95733500.0
          candidate_median: 41815000.0
          control_p95_over_median: 1.02
          candidate_p95_over_median: 1.045
          change_pct: -56.444
          ci95_low_pct: -56.822
          ci95_high_pct: -55.279
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 12
        system_cpu_ns:
          control_median: 640802500.0
          candidate_median: 646135500.0
          control_p95_over_median: 1.049
          candidate_p95_over_median: 1.073
          change_pct: 2.22
          ci95_low_pct: -1.29
          ci95_high_pct: 3.617
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 12
        peak_rss_bytes:
          control_median: 15114240.0
          candidate_median: 15040512.0
          control_p95_over_median: 1.006
          candidate_p95_over_median: 1.012
          change_pct: -0.162
          ci95_low_pct: -1.133
          ci95_high_pct: 0.489
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 12
      qualification:
        campaign_stage: exploratory
        classification: superior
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
    lines_changed: 1677
    new_dependencies: []
    new_unsafe_blocks: 0
    new_failure_modes:
      - "Companion multi-root validation of commit 93bd69e5a over 520 disjoint roots: parallel worker pool preserves deterministic request-order results, earliest-index failure and alias-overlap reporting, pre-failure snapshot saves only, and bounded thread budgets"
    notes: ""
  verdict:
    decision: accepted
    primary_job: roots-default-tree
    primary_metric: wall_ns
    change_pct: -52.115
    reason: "Resolves fdu-ich9 across 520 separate crate roots (--child-roots): roots-default-tree wall 327.9 to 152.3 ms (-52.12% [-54.76%, -43.54%], 2.15x), component -53.54%, user CPU -48.68%, minor faults -65.25%, invol ctx switches 16,932 to 1,452 (-91.27%), adaptive SUPERIOR; roots-summary wall 305.5 to 137.2 ms (-54.67% [-55.53%, -54.26%], 2.23x), component -56.28%, user CPU -56.44%, peak RSS -0.16%, minor faults -68.70%, invol ctx switches 15,782 to 1,089 (-93.35%), adaptive SUPERIOR; exact tallies across all 48 timed samples (uncontrolled host cpu_busy_pct 41.51%, load_1m 14.45 to 13.54)"
    commit: 93bd69e5a
    kept: candidate
---
Companion multi-root measurement for Block 6 (`93bd69e5a`) validating **H222
(`fdu-ich9`)** over 520 disjoint Cargo crate directories (`cargo-crates-520-frozen`,
`--child-roots`, 32,522 entries / 4,991 subdirectories / 27,531 files, external HFS+, 12
paired trials, uncontrolled host `cpu_busy_pct` 41.51%, `load_1m` 14.45 to 13.54).

When a multi-root request has `count >= pool_workers` and `pool_workers > 1`,
`run_roots_parallel` coordinates one bounded `std::thread::scope` of `pool_workers`
workers (capping per-root `workers.scan = Some(1)` and `workers.analysis = 1`), and
`walk_inline_with` runs each single-worker cold walk directly on the calling worker
thread using `DirectoryQueueState` with zero nested OS thread spawns or walk channels.
Results, deferred snapshot saves, progress root indices, and lowest-index error /
alias-overlap refusals are assembled strictly in request order `0..count`.

Results (`60cbbf736 → 93bd69e5a`, both jobs adaptive **SUPERIOR**, zero secondary
warnings):

- `roots-default-tree` (`--child-roots`): wall `327.9 → 152.3 ms` (`-52.12%`
  `[-54.76%, -43.54%]`, 2.15×, ACCEPT), component `315.1 → 143.1 ms` (`-53.54%`, 2.20×),
  user CPU `-48.68%`, minor faults `9,540 → 3,320` (`-65.25%`), involuntary context
  switches `16,932 → 1,452` (`-91.27%`), peak RSS `21.2 → 21.7 MiB` (`+2.05%`, within
  the +5% bound).
- `roots-summary` (`--child-roots`): wall `305.5 → 137.2 ms` (`-54.67%`
  `[-55.53%, -54.26%]`, 2.23×, ACCEPT), component `296.5 → 128.5 ms` (`-56.28%`, 2.31×),
  user CPU `-56.44%`, total CPU `-5.55%`, peak RSS `14.4 → 14.3 MiB` (`-0.16%`,
  noninferior), minor faults `9,097 → 2,848` (`-68.70%`), involuntary context switches
  `15,782 → 1,089` (`-93.35%`).
- All 48 timed samples produced exact tallies with zero invalid samples.
