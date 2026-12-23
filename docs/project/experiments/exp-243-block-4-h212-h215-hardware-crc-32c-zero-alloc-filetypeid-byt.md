---
title: "Block 4 (H212-H215): hardware CRC-32C, zero-alloc FileTypeId, byte-keyed PathSlotMap, and bulk O(D) ContentIndex restore (cargo-registry-src-frozen)"
softschema:
  contract: fdu.performance:Experiment/v1
  schema: experiment.schema.yaml
  envelope: experiment
  status: enforced
experiment:
  id: exp-243
  title: "Block 4 (H212-H215): hardware CRC-32C, zero-alloc FileTypeId, byte-keyed PathSlotMap, and bulk O(D) ContentIndex restore (cargo-registry-src-frozen)"
  date: "2026-12-23"
  hypotheses:
    - H212
    - H213
    - H214
    - H215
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
    trials: 12
    warmups: 3
    interleaved: true
    control: Block 3 engine (120d2c7ab)
    candidate: Block 4 HW CRC-32C + Cow FileTypeId + PathSlotMap + bulk O(D) ContentIndex (1e7fe56d4)
    control_binary:
      name: control
      sha256: 51fdb5cc18b854102010222e7afb551ad8049fcf360d7efb9c8b38037d99baad
      size_bytes: 4389408
      args: []
    candidate_binary:
      name: candidate
      sha256: 3205ecb6866a91d26745f13989c7d85dd96deaa2e7b827c13b1a87baef61c33b
      size_bytes: 4405984
      args: []
    toolchain: rustc 1.100.0 (0ef1bc386 2026-11-09)
    build_profile: release
    campaign_stage: exploratory
    confidence_interval: paired-bootstrap-median-95-v1
    stopping_rule: fixed-N-no-optional-stopping-v1
    run_artifact: docs/project/experiments/runs/exp-243/run.json.gz
  results:
    - job: all-units-cache-hit
      start_state: warm
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 227174062.5
          candidate_median: 206021625.0
          control_p95_over_median: 1.032
          candidate_p95_over_median: 1.077
          change_pct: -9.207
          ci95_low_pct: -9.342
          ci95_high_pct: -8.158
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 12
        component_ns:
          control_median: 167205125.0
          candidate_median: 147291187.5
          control_p95_over_median: 1.028
          candidate_p95_over_median: 1.03
          change_pct: -11.601
          ci95_low_pct: -12.32
          ci95_high_pct: -10.548
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 12
        cpu_ns:
          control_median: 223475000.0
          candidate_median: 202583500.0
          control_p95_over_median: 1.016
          candidate_p95_over_median: 1.022
          change_pct: -9.099
          ci95_low_pct: -9.291
          ci95_high_pct: -8.467
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 12
        user_cpu_ns:
          control_median: 212454000.0
          candidate_median: 191645500.0
          control_p95_over_median: 1.012
          candidate_p95_over_median: 1.022
          change_pct: -9.291
          ci95_low_pct: -10.013
          ci95_high_pct: -8.59
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 12
        system_cpu_ns:
          control_median: 11435000.0
          candidate_median: 10980000.0
          control_p95_over_median: 1.025
          candidate_p95_over_median: 1.05
          change_pct: -3.457
          ci95_low_pct: -6.86
          ci95_high_pct: 4.321
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 12
        blocked_ns:
          control_median: 3621583.0
          candidate_median: 3533625.0
          control_p95_over_median: 1.855
          candidate_p95_over_median: 3.292
          change_pct: -8.671
          ci95_low_pct: -20.515
          ci95_high_pct: 8.555
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 12
        peak_rss_bytes:
          control_median: 70213632.0
          candidate_median: 65904640.0
          control_p95_over_median: 1.006
          candidate_p95_over_median: 1.002
          change_pct: -6.032
          ci95_low_pct: -6.57
          ci95_high_pct: -5.647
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
    - job: code-sloc-cache-hit
      start_state: warm
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 224023313.0
          candidate_median: 206758979.0
          control_p95_over_median: 1.1
          candidate_p95_over_median: 1.035
          change_pct: -7.701
          ci95_low_pct: -9.182
          ci95_high_pct: -7.127
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 12
        component_ns:
          control_median: 163990396.0
          candidate_median: 145730500.0
          control_p95_over_median: 1.121
          candidate_p95_over_median: 1.041
          change_pct: -10.488
          ci95_low_pct: -11.763
          ci95_high_pct: -10.168
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 12
        cpu_ns:
          control_median: 220643500.0
          candidate_median: 201973500.0
          control_p95_over_median: 1.021
          candidate_p95_over_median: 1.024
          change_pct: -8.074
          ci95_low_pct: -8.729
          ci95_high_pct: -7.501
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 12
        user_cpu_ns:
          control_median: 208521000.0
          candidate_median: 189931500.0
          control_p95_over_median: 1.018
          candidate_p95_over_median: 1.027
          change_pct: -8.555
          ci95_low_pct: -9.035
          ci95_high_pct: -7.823
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 12
        system_cpu_ns:
          control_median: 12259500.0
          candidate_median: 11625500.0
          control_p95_over_median: 1.124
          candidate_p95_over_median: 1.111
          change_pct: -9.298
          ci95_low_pct: -12.607
          ci95_high_pct: 7.999
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 12
        blocked_ns:
          control_median: 4296875.0
          candidate_median: 4334521.0
          control_p95_over_median: 5.178
          candidate_p95_over_median: 2.648
          change_pct: -5.305
          ci95_low_pct: -26.621
          ci95_high_pct: 46.563
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 12
        peak_rss_bytes:
          control_median: 63930368.0
          candidate_median: 59957248.0
          control_p95_over_median: 1.015
          candidate_p95_over_median: 1.006
          change_pct: -6.576
          ci95_low_pct: -6.857
          ci95_high_pct: -5.793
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
    - job: content-alternating-units
      start_state: warm
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 417748479.0
          candidate_median: 359811813.0
          control_p95_over_median: 1.131
          candidate_p95_over_median: 1.224
          change_pct: -11.975
          ci95_low_pct: -13.424
          ci95_high_pct: -10.654
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 12
        component_ns:
          control_median: 353520687.5
          candidate_median: 300325354.0
          control_p95_over_median: 1.151
          candidate_p95_over_median: 1.243
          change_pct: -14.015
          ci95_low_pct: -15.085
          ci95_high_pct: -11.152
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 12
        cpu_ns:
          control_median: 392418000.0
          candidate_median: 349528000.0
          control_p95_over_median: 1.036
          candidate_p95_over_median: 1.051
          change_pct: -10.417
          ci95_low_pct: -11.513
          ci95_high_pct: -9.376
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 12
        user_cpu_ns:
          control_median: 370767500.0
          candidate_median: 332931500.0
          control_p95_over_median: 1.026
          candidate_p95_over_median: 1.037
          change_pct: -10.278
          ci95_low_pct: -11.138
          ci95_high_pct: -9.45
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 12
        system_cpu_ns:
          control_median: 21140000.0
          candidate_median: 17573500.0
          control_p95_over_median: 1.236
          candidate_p95_over_median: 1.258
          change_pct: -14.985
          ci95_low_pct: -20.191
          ci95_high_pct: -1.966
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 12
        blocked_ns:
          control_median: 23656479.0
          candidate_median: 11432375.5
          control_p95_over_median: 2.779
          candidate_p95_over_median: 6.184
          change_pct: -35.182
          ci95_low_pct: -56.763
          ci95_high_pct: -14.269
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 12
        peak_rss_bytes:
          control_median: 70074368.0
          candidate_median: 65691648.0
          control_p95_over_median: 1.006
          candidate_p95_over_median: 1.002
          change_pct: -6.23
          ci95_low_pct: -6.738
          ci95_high_pct: -5.722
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
    - job: content-cache-hit
      start_state: warm
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 231586104.0
          candidate_median: 210423458.5
          control_p95_over_median: 1.054
          candidate_p95_over_median: 1.111
          change_pct: -8.347
          ci95_low_pct: -11.133
          ci95_high_pct: -5.504
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 12
        component_ns:
          control_median: 168102625.0
          candidate_median: 149775896.0
          control_p95_over_median: 1.044
          candidate_p95_over_median: 1.113
          change_pct: -8.653
          ci95_low_pct: -14.255
          ci95_high_pct: -6.261
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 12
        cpu_ns:
          control_median: 217610000.0
          candidate_median: 203062000.0
          control_p95_over_median: 1.032
          candidate_p95_over_median: 1.038
          change_pct: -7.363
          ci95_low_pct: -7.85
          ci95_high_pct: -6.324
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 12
        user_cpu_ns:
          control_median: 205602000.0
          candidate_median: 191060500.0
          control_p95_over_median: 1.02
          candidate_p95_over_median: 1.025
          change_pct: -7.57
          ci95_low_pct: -8.091
          ci95_high_pct: -6.425
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 12
        system_cpu_ns:
          control_median: 12189000.0
          candidate_median: 12105000.0
          control_p95_over_median: 1.268
          candidate_p95_over_median: 1.148
          change_pct: -4.54
          ci95_low_pct: -9.889
          ci95_high_pct: 0.423
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 12
        blocked_ns:
          control_median: 12482125.0
          candidate_median: 6327708.5
          control_p95_over_median: 1.609
          candidate_p95_over_median: 4.578
          change_pct: -28.673
          ci95_low_pct: -55.017
          ci95_high_pct: 18.178
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 12
        peak_rss_bytes:
          control_median: 63266816.0
          candidate_median: 59375616.0
          control_p95_over_median: 1.013
          candidate_p95_over_median: 1.006
          change_pct: -6.209
          ci95_low_pct: -7.358
          ci95_high_pct: -4.854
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
    - job: document-cache-hit
      start_state: warm
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 226028042.0
          candidate_median: 207894125.0
          control_p95_over_median: 1.027
          candidate_p95_over_median: 1.049
          change_pct: -8.596
          ci95_low_pct: -9.061
          ci95_high_pct: -6.088
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 12
        component_ns:
          control_median: 164643625.0
          candidate_median: 147825437.5
          control_p95_over_median: 1.029
          candidate_p95_over_median: 1.034
          change_pct: -10.926
          ci95_low_pct: -11.424
          ci95_high_pct: -9.601
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 12
        cpu_ns:
          control_median: 222106500.0
          candidate_median: 204323500.0
          control_p95_over_median: 1.008
          candidate_p95_over_median: 1.025
          change_pct: -8.554
          ci95_low_pct: -8.968
          ci95_high_pct: -7.418
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 12
        user_cpu_ns:
          control_median: 208691500.0
          candidate_median: 191366500.0
          control_p95_over_median: 1.007
          candidate_p95_over_median: 1.02
          change_pct: -8.512
          ci95_low_pct: -9.037
          ci95_high_pct: -7.923
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 12
        system_cpu_ns:
          control_median: 13369000.0
          candidate_median: 12915000.0
          control_p95_over_median: 1.104
          candidate_p95_over_median: 1.099
          change_pct: -5.522
          ci95_low_pct: -11.328
          ci95_high_pct: 1.589
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 12
        blocked_ns:
          control_median: 3679541.5
          candidate_median: 3865333.0
          control_p95_over_median: 2.431
          candidate_p95_over_median: 2.326
          change_pct: -10.567
          ci95_low_pct: -22.787
          ci95_high_pct: 15.736
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 12
        peak_rss_bytes:
          control_median: 69918720.0
          candidate_median: 64937984.0
          control_p95_over_median: 1.002
          candidate_p95_over_median: 1.004
          change_pct: -6.997
          ci95_low_pct: -7.364
          ci95_high_pct: -6.115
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
    lines_changed: 985
    new_dependencies: []
    new_unsafe_blocks: 2
    new_failure_modes:
      - "Platform-gated unsafe CRC-32C intrinsics (2 unsafe call sites to 2 target_feature helpers) could diverge from slicing-by-8 if misaligned/tail handling differed; mitigated by slice-bounded as_chunks::<8>() / split_first_chunk and exhaustive 129-length x 8-offset differential tests"
      - "Unix PathSlotMap or unix_path_bytes_stay_inside_root could diverge from Path::components() on non-canonical paths; mitigated by reusing needs_normalization/normalized and differential unit tests"
    notes: "Zero new dependencies. One #[allow(unsafe_code)] dispatch function with two tightly scoped unsafe blocks (aarch64 crc, x86_64 sse4.2) behind std::arch::is_*_feature_detected! with zero raw pointers; Unix PathSlotMap open-addressed table with HashMap fallback on non-Unix."
  verdict:
    decision: accepted
    primary_job: all-units-cache-hit
    primary_metric: wall_ns
    change_pct: -9.207
    reason: "All 5 warm sidecar jobs accepted cleanly on wall, component, and peak RSS: all-units-cache-hit wall -9.21% [-9.34%, -8.16%] / component -11.60% / RSS -6.03%; content-alternating-units wall -11.97% [-13.42%, -10.65%] / component -14.02% / RSS -6.23%; single-unit cache hits wall -7.70% to -8.60%, recovering the ~10% per-unit sidecar warm-open cost (fdu-j5jh) with exact digests across all 120 timed samples."
    commit: 1e7fe56d4
    kept: candidate
---
## What the profile suggested

After Block 3 (`120d2c7ab`), warm per-unit content sidecar restores (`fdu-j5jh`) on
`cargo-registry-src-frozen` (32,526 entries, 27,533 files) were dominated by four
avoidable per-file costs observed under `FDU_COUNTERS=1`:

1. **Software CRC-32C verification (`H212`, `fdu-6kyn`):** every snapshot and per-unit
   sidecar (`lines`, `code`, `words`) still hashed its bytes with software slicing-by-8
   despite hardware CRC-32C instructions on Apple Silicon (`ARMv8 crc`) and `x86_64`
   (`SSE4.2`).
2. **Per-record `FileTypeId` heap allocations (`H213`):** `FileTypeId(String)` and
   `read_unit_record`’s `String::from_utf8(reader.bytes(...))` allocated one heap
   `String` per restored file for static rule identifiers like `"rust"` and
   `"markdown"`.
3. **Path cloning and component-walking `Join.by_path` (`H214`):** building
   `RestoreCandidates::by_path` (`HashMap<PathBuf, usize>`) cloned all 27,533 relative
   `PathBuf`s and probed via `Path::components()` on every sidecar record, while
   `record_path` re-walked `Path::components()` to validate relative paths.
4. **Incremental `BTreeMap` inserts and `BTreeMap` coverage churn in `ContentIndex`
   (`H215`):** `load_content_cache` called `apply_restored_analysis` 27,533 times into
   `ContentIndex.files` (`BTreeMap`), and `rebuild_rollups` accumulated directory
   roll-ups through per-file `BTreeMap<CoverageReason, u64>` updates and repeated parent
   path lookups.

## What changed

Composite commit `1e7fe56d4` implements `H212`–`H215` across
`crates/fdu-core/src/{snapshot.rs,classify.rs,content.rs,index.rs,content/content_model.rs,content/content_cache.rs,content/content_index.rs}`
with zero new dependencies:

- **`H212` (`snapshot.rs`):** Runtime-dispatched hardware CRC-32C (`aarch64` `crc` via
  `is_aarch64_feature_detected!("crc")` and `x86_64` `sse4.2` via
  `is_x86_feature_detected!("sse4.2")`, with one `#[allow(unsafe_code)]` dispatch
  function holding two tightly scoped `unsafe` blocks calling two safe
  `#[target_feature]` helpers operating strictly on bounded slices via
  `as_chunks::<8>()` and `split_first_chunk`), differential-tested against slicing-by-8
  across 129 lengths × 8 alignment offsets plus chunked updates, plus upfront
  `index.try_reserve_entries(expected_entries)` in `snapshot::load`.
- **`H213` (`classify.rs`, `content_cache.rs`):** Changed `FileTypeId` to
  `Cow<'static, str>`, added `STATIC_TYPE_IDS` O(1) interning for all compiled rule
  identifiers plus `"unknown"`, added `TypeRule.static_id`, and switched
  `read_unit_record` to zero-allocation `reader.slice(...)` +
  `FileTypeId::from_cache_str`.
- **`H214` (`content_model.rs`, `content_cache.rs`, `index.rs`):** Introduced
  `HasRelativePath` and `PathSlotMap` (Unix open-addressed `Vec<u32>` keyed by
  normalized path bytes with `RandomState`, preserving trailing-separator alias
  collapse; non-Unix retains `HashMap<PathBuf, usize>`), fast Unix relative-path
  validation (`unix_path_bytes_stay_inside_root`, differential-tested against
  `Path::components()`), and concurrent multi-unit `save_units_within` via
  `std::thread::scope`.
- **`H215` (`content_index.rs`, `content_cache.rs`, `index.rs`):** Replaced repeated
  `BTreeMap` inserts during sidecar restore with single-`Vec` `commit_restored_batch`
  (in-place normalization, deterministic stable sort, O(N) sorted `BTreeMap::from_iter`
  bulk construction, enforcing `AdmittedRecord` tier identity inside `ContentIndex`),
  eliminated `remove`-before-`insert` in incremental `insert_record` via
  `BTreeMap::entry`, and replaced `rebuild_rollups` with stack-allocated `[u64; 8]`
  `FastMetricTally`, byte-keyed `dir_index: HashMap<&[u8], usize>`, adjacent-sibling
  parent caching, and O(D) reverse-index bottom-up merging (`parent_idx < idx` by
  construction).

## Separate `FDU_COUNTERS=1` diagnostic

Before paired timing, a separate instrumented probe (`FDU_COUNTERS=1`, outside timed
runs) on `cargo-registry-src-frozen` measured the targeted phase reductions:

- `all-units-cache-hit`: `sidecar parse` `13,456 → 6,381 µs` (−52.6%),
  `sidecar candidate-map` `12,401 → 10,933 µs` (−11.8%), `sidecar apply`
  `38,047 → 26,770 µs` (−29.6%), total allocations `501,268 → 439,300` (−61,968).
- `content-alternating-units`: `sidecar parse` `19.8 → 11.4 ms` (−42.6%),
  `sidecar apply` `76.2 → 57.2 ms` (−24.9%), total allocations `894,330 → 770,393`
  (−123,937).

## Paired results and interpretation

Across all five warm-content jobs on `cargo-registry-src-frozen` (12 interleaved pairs,
3 warmups, 120/120 valid timed samples, identical `engine_digest` and `content.digest`
per job, zero tree mutations):

- **`all-units-cache-hit` (primary):** wall **`227.2 → 206.0 ms` (−9.21%
  [−9.34%, −8.16%])**, component **`167.2 → 147.3 ms` (−11.60% [−12.32%, −10.55%])**,
  peak RSS **`67.0 → 62.9 MiB` (−6.03%)**, minor faults −5.72%.
- **`content-alternating-units`:** wall **`417.7 → 359.8 ms` (−11.97%
  [−13.42%, −10.65%])**, component **`353.5 → 300.3 ms` (−14.02% [−15.09%, −11.15%])**,
  peak RSS **`66.8 → 62.6 MiB` (−6.23%)**, system CPU −14.98%, involuntary context
  switches −23.18%. Minor faults rose slightly (`5,573 → 5,802`, +4.12%) due to the
  second back-to-back bulk `Vec` restore touching fresh arena pages before freeing the
  previous tier, while peak RSS still dropped by 4.2 MiB (−6.23%).
- **`content-cache-hit`:** wall **`231.6 → 210.4 ms` (−8.35% [−11.13%, −5.50%])**,
  component **`−8.65%`**, peak RSS −6.21%, minor faults −5.83%.
- **`code-sloc-cache-hit`:** wall **`224.0 → 206.8 ms` (−7.70% [−9.18%, −7.13%])**,
  component **`−10.49%`**, peak RSS −6.58%, minor faults −6.19%.
- **`document-cache-hit`:** wall **`226.0 → 207.9 ms` (−8.60% [−9.06%, −6.09%])**,
  component **`−10.93%`**, peak RSS −7.00%, minor faults −6.63%.

**Host regime note:** Exploratory run on a bare-metal Apple M1 Pro on AC power
(`thermal_pressure: normal`) under shared desktop ambient load (`cpu_busy_pct: 49.2%`,
`load_1m: 13.8 → 11.6`). Despite ambient load, every wall, component, CPU, and RSS
confidence interval is tight and well clear of the 3% acceptance bar, recovering the
~10% per-unit sidecar warm-open overhead tracked in `fdu-j5jh` on macOS. Linux
validation remains scheduled for Tier 2 (`fdu-8d8o`).
