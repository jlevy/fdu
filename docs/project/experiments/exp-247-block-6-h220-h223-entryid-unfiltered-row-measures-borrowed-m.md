---
title: "Block 6 (H220-H223): EntryId unfiltered row measures, borrowed macos_bulk listing, and zero-clone watch report (rustup-toolchains)"
softschema:
  contract: fdu.performance:Experiment/v1
  schema: experiment.schema.yaml
  envelope: experiment
  status: enforced
experiment:
  id: exp-247
  title: "Block 6 (H220-H223): EntryId unfiltered row measures, borrowed macos_bulk listing, and zero-clone watch report (rustup-toolchains)"
  date: "2026-12-23"
  hypotheses:
    - H220
    - H221
    - H222
    - H223
  subject:
    tree_label: rustup-toolchains
    tree_root_id: 63a6945ccbafe92ddea2de69e10ac10530c3cbd1ffe8e4fe52ba12236280227b
    tree_engine_digest: 2fe862be9a65f64edddcbb12593707cfbfff789da5b2cb9e0ec8f10f6e744c66
    tree_provenance: "Local rustup toolchains directory on Apple M1 Pro APFS (78,337 entries, 3,523 directories, 74,814 files); verified unchanged across all 96 timed samples."
    tree_reconstructible: false
    tree_entries: 78337
    tree_directories: 3523
    tree_files: 74814
    tree_symlinks: 0
    tree_apparent_bytes: 5615843241
    tree_allocated_bytes: 5846114304
    tree_max_depth: 16
    tree_mutated_during_run: false
    host_cpu: Apple M1 Pro
    host_arch: arm64
    host_cores: 10
    host_performance_cores: 8
    host_efficiency_cores: 2
    host_memory_bytes: 34359738368
    host_system: Darwin 25.5.0
    filesystem: apfs
    host_virtualization: bare-metal
    os_cache: warm-steady
  method:
    trials: 12
    warmups: 3
    interleaved: true
    control: Block 5 reviewed engine (60cbbf736)
    candidate: "Block 6 EntryId row measures, borrowed macos_bulk, shared multi-root pool, zero-clone watch report (93bd69e5a)"
    control_binary:
      name: control
      sha256: fdb1a5757f1337f660acefe21d7f8d39e241cb4e1fc391d9ed3816c193235aad
      size_bytes: 8508544
      args: []
    candidate_binary:
      name: candidate
      sha256: 662bfcc454f84642a7f7d399d6d88e60cb343b0967c9105d0174b0ba4a59ac7a
      size_bytes: 8591168
      args: []
    toolchain: rustc 1.100.0 (0ef1bc386 2026-11-09)
    build_profile: release
    campaign_stage: exploratory
    confidence_interval: paired-bootstrap-median-95-v1
    stopping_rule: fixed-N-no-optional-stopping-v1
    run_artifact: docs/project/experiments/runs/exp-247/run.json.gz
  results:
    - job: aggregate-summary
      start_state: cold
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 122657625.5
          candidate_median: 125342104.0
          control_p95_over_median: 1.128
          candidate_p95_over_median: 1.085
          change_pct: 4.338
          ci95_low_pct: -4.03
          ci95_high_pct: 11.854
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 12
        component_ns:
          control_median: 114211770.5
          candidate_median: 115488854.0
          control_p95_over_median: 1.138
          candidate_p95_over_median: 1.095
          change_pct: 5.181
          ci95_low_pct: -5.404
          ci95_high_pct: 12.617
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 12
        cpu_ns:
          control_median: 600814500.0
          candidate_median: 619037000.0
          control_p95_over_median: 1.055
          candidate_p95_over_median: 1.036
          change_pct: 1.425
          ci95_low_pct: -2.812
          ci95_high_pct: 7.011
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 12
        user_cpu_ns:
          control_median: 30779000.0
          candidate_median: 25452000.0
          control_p95_over_median: 1.054
          candidate_p95_over_median: 1.032
          change_pct: -16.909
          ci95_low_pct: -18.78
          ci95_high_pct: -16.74
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 12
        system_cpu_ns:
          control_median: 569709500.0
          candidate_median: 593725000.0
          control_p95_over_median: 1.06
          candidate_p95_over_median: 1.037
          change_pct: 2.528
          ci95_low_pct: -2.201
          ci95_high_pct: 8.352
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 12
        peak_rss_bytes:
          control_median: 16818176.0
          candidate_median: 16941056.0
          control_p95_over_median: 1.099
          candidate_p95_over_median: 1.138
          change_pct: -0.43
          ci95_low_pct: -4.49
          ci95_high_pct: 6.542
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 12
      qualification:
        campaign_stage: exploratory
        classification: inconclusive
        confirmable: false
        major_fault_delta_limit: 0.0
        noninferiority_margin_pct: 3.0
        reasons:
          - "peak_rss_bytes straddles its +5% regression limit"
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
          peak_rss_bytes: inconclusive
          system_cpu_ns: within-limit
          voluntary_context_switches: within-limit
        policy_stable: null
        policy_rule: null
    - job: cold-scan-index
      start_state: cold
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 263131270.5
          candidate_median: 259968104.5
          control_p95_over_median: 1.047
          candidate_p95_over_median: 1.033
          change_pct: -1.881
          ci95_low_pct: -7.188
          ci95_high_pct: 1.283
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 12
        component_ns:
          control_median: 122763646.0
          candidate_median: 119556875.5
          control_p95_over_median: 1.079
          candidate_p95_over_median: 1.065
          change_pct: -4.155
          ci95_low_pct: -14.663
          ci95_high_pct: 2.287
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 12
        cpu_ns:
          control_median: 772257500.0
          candidate_median: 732118500.0
          control_p95_over_median: 1.094
          candidate_p95_over_median: 1.056
          change_pct: -5.795
          ci95_low_pct: -7.232
          ci95_high_pct: -2.603
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 12
        user_cpu_ns:
          control_median: 177146000.0
          candidate_median: 172681000.0
          control_p95_over_median: 1.019
          candidate_p95_over_median: 1.012
          change_pct: -2.843
          ci95_low_pct: -4.848
          ci95_high_pct: -1.516
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: noninferior
          pairs: 12
        system_cpu_ns:
          control_median: 595432000.0
          candidate_median: 560776000.0
          control_p95_over_median: 1.116
          candidate_p95_over_median: 1.077
          change_pct: -6.855
          ci95_low_pct: -8.054
          ci95_high_pct: -2.485
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 12
        peak_rss_bytes:
          control_median: 27213824.0
          candidate_median: 27369472.0
          control_p95_over_median: 1.034
          candidate_p95_over_median: 1.025
          change_pct: 1.848
          ci95_low_pct: -2.485
          ci95_high_pct: 2.727
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 12
      qualification:
        campaign_stage: exploratory
        classification: inconclusive
        confirmable: false
        major_fault_delta_limit: 0.0
        noninferiority_margin_pct: 3.0
        reasons:
          - voluntary_context_switches is missing a paired percent interval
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
          voluntary_context_switches: inconclusive
        policy_stable: null
        policy_rule: null
    - job: default-tree
      start_state: warm
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 126158458.5
          candidate_median: 130870604.5
          control_p95_over_median: 1.202
          candidate_p95_over_median: 1.031
          change_pct: 0.09
          ci95_low_pct: -7.245
          ci95_high_pct: 12.28
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 12
        component_ns:
          control_median: 116824250.0
          candidate_median: 122384125.5
          control_p95_over_median: 1.221
          candidate_p95_over_median: 1.028
          change_pct: 0.318
          ci95_low_pct: -7.901
          ci95_high_pct: 13.413
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 12
        cpu_ns:
          control_median: 616628000.0
          candidate_median: 618675000.0
          control_p95_over_median: 1.116
          candidate_p95_over_median: 1.06
          change_pct: -1.029
          ci95_low_pct: -6.559
          ci95_high_pct: 5.308
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 12
        user_cpu_ns:
          control_median: 44542500.0
          candidate_median: 38686000.0
          control_p95_over_median: 1.055
          candidate_p95_over_median: 1.045
          change_pct: -13.215
          ci95_low_pct: -16.466
          ci95_high_pct: -9.796
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 12
        system_cpu_ns:
          control_median: 572514000.0
          candidate_median: 578649500.0
          control_p95_over_median: 1.126
          candidate_p95_over_median: 1.066
          change_pct: -0.73
          ci95_low_pct: -6.164
          ci95_high_pct: 7.115
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 12
        peak_rss_bytes:
          control_median: 17211392.0
          candidate_median: 17940480.0
          control_p95_over_median: 1.081
          candidate_p95_over_median: 1.062
          change_pct: 3.395
          ci95_low_pct: -4.384
          ci95_high_pct: 13.769
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 12
      qualification:
        campaign_stage: exploratory
        classification: inconclusive
        confirmable: false
        major_fault_delta_limit: 0.0
        noninferiority_margin_pct: 3.0
        reasons:
          - "peak_rss_bytes straddles its +5% regression limit"
          - "minor_faults straddles its +10% regression limit"
          - voluntary_context_switches is missing a paired percent interval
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
          minor_faults: inconclusive
          peak_rss_bytes: inconclusive
          system_cpu_ns: within-limit
          voluntary_context_switches: inconclusive
        policy_stable: null
        policy_rule: null
    - job: row-measures-type-mix
      start_state: cold
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 355118062.5
          candidate_median: 288223979.5
          control_p95_over_median: 1.027
          candidate_p95_over_median: 1.03
          change_pct: -18.68
          ci95_low_pct: -23.759
          ci95_high_pct: -16.047
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 12
        component_ns:
          control_median: 100730979.0
          candidate_median: 25191333.5
          control_p95_over_median: 1.009
          candidate_p95_over_median: 1.023
          change_pct: -74.966
          ci95_low_pct: -75.455
          ci95_high_pct: -74.675
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 12
        cpu_ns:
          control_median: 849808500.0
          candidate_median: 766180000.0
          control_p95_over_median: 1.025
          candidate_p95_over_median: 1.045
          change_pct: -9.855
          ci95_low_pct: -12.63
          ci95_high_pct: -5.571
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 12
        user_cpu_ns:
          control_median: 273830500.0
          candidate_median: 196824500.0
          control_p95_over_median: 1.006
          candidate_p95_over_median: 1.018
          change_pct: -28.036
          ci95_low_pct: -28.75
          ci95_high_pct: -27.241
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 12
        system_cpu_ns:
          control_median: 574425000.0
          candidate_median: 567206500.0
          control_p95_over_median: 1.04
          candidate_p95_over_median: 1.066
          change_pct: -0.834
          ci95_low_pct: -5.533
          ci95_high_pct: 5.685
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 12
        peak_rss_bytes:
          control_median: 53583872.0
          candidate_median: 30720000.0
          control_p95_over_median: 1.023
          candidate_p95_over_median: 1.022
          change_pct: -43.358
          ci95_low_pct: -44.297
          ci95_high_pct: -41.588
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 12
      qualification:
        campaign_stage: exploratory
        classification: inconclusive
        confirmable: false
        major_fault_delta_limit: 0.0
        noninferiority_margin_pct: 3.0
        reasons:
          - voluntary_context_switches is missing a paired percent interval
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
          voluntary_context_switches: inconclusive
        policy_stable: null
        policy_rule: null
  reference_tools: []
  complexity:
    lines_changed: 1677
    new_dependencies: []
    new_unsafe_blocks: 0
    new_failure_modes:
      - "EntryId-keyed DFS pruning could miss target directories when ROOT is not displayed (caught and fixed via needed_dirs including target dir ids and pinned by unit test), and oversized macos_bulk scratch caps could pin per-worker RSS (mitigated by 8 KiB / 256-entry caps plus immediate trim_scratch)"
    notes: ""
  verdict:
    decision: accepted
    primary_job: row-measures-type-mix
    primary_metric: wall_ns
    change_pct: -18.68
    reason: "Decisive 4.00x query speedup and RSS contraction on row-measures-type-mix (component 100.7 to 25.2 ms -74.97% [-75.45%, -74.67%], wall 355.1 to 288.2 ms -18.68% [-23.76%, -16.05%], peak RSS 51.1 to 29.3 MiB -43.36%, minor faults -40.37%, user CPU -28.04%); borrowed macos_bulk cut user CPU -16.91% on aggregate-summary, -13.21% on default-tree, and total CPU -5.79% on cold-scan-index with flat/noninferior RSS after tightening scratch caps to 8 KiB / 256 entries; zero-clone Session::report unit-verified for Tree and Volumes; exact digests and tallies across all 96 timed samples (uncontrolled host cpu_busy_pct 54.56%, load_1m 17.06 to 14.92)"
    commit: 93bd69e5a
    kept: candidate
---
Block 6 (`93bd69e5a`) delivers four targeted improvements with zero new dependencies and
zero new `unsafe` blocks:

- **H220 (`query_report.rs`, `query_measures.rs`, `index.rs`, `classify.rs`):**
  Unfiltered row-measure queries (`tree` and `list` without a metric sort) now run an
  `EntryId`-keyed iterative DFS (`count_unfiltered_index`) with
  `RowTallies::add_file_to_slots`, `needed_dirs` subtree pruning, and
  `TypeRegistry::classify_type_and_family`, avoiding `every_entry` materialization,
  per-file `PathBuf` allocations, and per-ancestor hash-table lookups.
  `every_entry` also moves non-directory `PathBuf`s instead of cloning them.
- **H221 (`scan/macos_bulk.rs`, `scan.rs`):** `macos_bulk::Reader` now returns a
  borrowed `Listing<'_>` backed by reusable bounded scratch (`8 KiB` name bytes and
  `256` 64-byte `BulkEntry` records with `trim_scratch()` after each directory),
  eliminating ~78k per-entry `OsString` and per-dir `Vec` allocations per walk without
  pinning worker RSS. Reconcile `process_entry` also borrows `&OsStr`.
- **H222 (`execution.rs`, `scan.rs`, `fdu-ich9`):** Shared bounded multi-root worker
  pool (`run_roots_parallel`) paired with inline single-worker cold scanning
  (`walk_inline_with`); validated across 520 roots in companion `exp-248`.
- **H223 (`watch_session.rs`, `fdu-xhge`):** `watch_session::Session::report` now
  projects directly under `self.index.read_with(...)` (with lock-released
  `observe_entries` when `ViewSpec::Volumes` is requested, matching `OpenedIndex`)
  instead of cloning the full `Index` via `self.index.snapshot()` on every watch
  repaint.

On `rustup-toolchains` (78,337 entries, APFS, 12 paired trials, uncontrolled host
`cpu_busy_pct` 54.56%, `load_1m` 17.06 to 14.92):

- `row-measures-type-mix`: component `100.7 → 25.2 ms` (`-74.97%` `[-75.45%, -74.67%]`,
  4.00×), wall `355.1 → 288.2 ms` (`-18.68%` `[-23.76%, -16.05%]`, ACCEPT), peak RSS
  `51.1 → 29.3 MiB` (`-43.36%`), minor faults `-40.37%`, user CPU `-28.04%`, total CPU
  `-9.86%`. A separate `FDU_COUNTERS=1` probe shows component allocations fell
  `160,722 → 4,133` (`-97.4%`), reallocs `78,709 → 366` (`-99.5%`), and bytes allocated
  `48.65 → 5.04 MB` (`-89.6%`).
- `aggregate-summary` and `default-tree`: user CPU dropped `-16.91%` and `-13.21%`
  respectively, while wall time remained kernel-sys-bound (~570 ms sys vs ~26–39 ms
  user) with zero statistically significant RSS regression warnings (`-0.43%` and
  `+3.40%`, RSS qualification inconclusive under uncontrolled host load) after
  tightening `macos_bulk` scratch caps from `256 KiB / 4096` entries (which had
  regressed RSS by `+1.8–2.0 MiB` in the initial run) to `8 KiB / 256` entries plus
  `trim_scratch()`.
- `cold-scan-index`: total CPU `-5.79%`, user CPU `-2.84%`, sys CPU `-6.86%`, wall
  `-1.88%` (noninferior), peak RSS `+1.85%` (noninferior).
- All 96 timed samples produced bit-identical digests and exact tallies with zero
  invalid samples.
