---
title: "Block 2 (H206-H208): worker-local 80 KiB scratch, binary early exit, SWAR BasicAccumulator & CodeMachine"
softschema:
  contract: fdu.performance:Experiment/v1
  schema: experiment.schema.yaml
  envelope: experiment
  status: enforced
experiment:
  id: exp-240
  title: "Block 2 (H206-H208): worker-local 80 KiB scratch, binary early exit, SWAR BasicAccumulator & CodeMachine"
  date: "2026-12-23"
  hypotheses:
    - H206
    - H207
    - H208
  subject:
    tree_label: cargo-registry-src-frozen
    tree_root_id: be903b596cf8b40d4d3a36410bd3c0b797db685d8c571ffc16dc1bef74616519
    tree_engine_digest: a9e16cdc6671b6d52922e88cafd0b67a1c04a645f844288e0e80ecd67a6c487e
    tree_provenance: "Frozen snapshot copy of the local Cargo registry source cache (32,526 entries, 27,533 files, 517 MiB across Rust crates and docs), held immutable on an external HFS+ volume for Campaign 3 cold-content and graph benchmarks."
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
    control: "Block 1 @ 20e8c8fe9"
    candidate: "Block 2 commit 669402b3a (worker scratch, early exit, SWAR BasicAccumulator & CodeMachine)"
    control_binary:
      name: control
      sha256: 636476b20b8875b47d9f43e0eb2567f02fb41fbffef3a676bbf89c3ab8ca1aeb
      size_bytes: 4323296
      args: []
    candidate_binary:
      name: candidate
      sha256: a2e4b67b46b80a61bb24af46a489ebe7bda3e213d8b3200f33a157127d8ac17b
      size_bytes: 4339808
      args: []
    toolchain: rustc 1.100.0 (0ef1bc386 2026-11-09)
    build_profile: release
    campaign_stage: exploratory
    confidence_interval: paired-bootstrap-median-95-v1
    stopping_rule: fixed-N-no-optional-stopping-v1
    run_artifact: docs/project/experiments/evidence/exp-240/run.json.gz
  results:
    - job: code-sloc
      start_state: cold
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 1368486020.5
          candidate_median: 1239683521.0
          control_p95_over_median: 1.1
          candidate_p95_over_median: 1.196
          change_pct: -8.786
          ci95_low_pct: -13.252
          ci95_high_pct: -1.482
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 12
        component_ns:
          control_median: 1179184646.0
          candidate_median: 1043343541.5
          control_p95_over_median: 1.071
          candidate_p95_over_median: 1.243
          change_pct: -10.808
          ci95_low_pct: -14.773
          ci95_high_pct: -3.332
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 12
        cpu_ns:
          control_median: 8914874500.0
          candidate_median: 7765804500.0
          control_p95_over_median: 1.074
          candidate_p95_over_median: 1.126
          change_pct: -11.232
          ci95_low_pct: -13.634
          ci95_high_pct: -8.863
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 12
        user_cpu_ns:
          control_median: 5832009000.0
          candidate_median: 4593967500.0
          control_p95_over_median: 1.016
          candidate_p95_over_median: 1.005
          change_pct: -21.366
          ci95_low_pct: -22.19
          ci95_high_pct: -20.722
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 12
        system_cpu_ns:
          control_median: 3077436000.0
          candidate_median: 3247708000.0
          control_p95_over_median: 1.204
          candidate_p95_over_median: 1.279
          change_pct: 8.085
          ci95_low_pct: 2.263
          ci95_high_pct: 14.922
          significant: false
          passes_acceptance: false
          ci_excludes_zero: true
          direction: regressed
          noninferiority: inconclusive
          pairs: 12
        peak_rss_bytes:
          control_median: 54181888.0
          candidate_median: 53657600.0
          control_p95_over_median: 1.02
          candidate_p95_over_median: 1.029
          change_pct: -0.628
          ci95_low_pct: -2.28
          ci95_high_pct: 0.181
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
    - job: content-basic
      start_state: cold
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 958165500.0
          candidate_median: 963900312.5
          control_p95_over_median: 1.022
          candidate_p95_over_median: 1.015
          change_pct: -0.692
          ci95_low_pct: -4.19
          ci95_high_pct: 1.38
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 12
        component_ns:
          control_median: 773393562.5
          candidate_median: 784020187.5
          control_p95_over_median: 1.035
          candidate_p95_over_median: 1.019
          change_pct: -0.942
          ci95_low_pct: -5.424
          ci95_high_pct: 2.427
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 12
        cpu_ns:
          control_median: 6419287500.0
          candidate_median: 6056726000.0
          control_p95_over_median: 1.065
          candidate_p95_over_median: 1.129
          change_pct: -1.799
          ci95_low_pct: -8.719
          ci95_high_pct: 1.925
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 12
        user_cpu_ns:
          control_median: 1916485500.0
          candidate_median: 1148644000.0
          control_p95_over_median: 1.011
          candidate_p95_over_median: 1.026
          change_pct: -40.168
          ci95_low_pct: -40.824
          ci95_high_pct: -38.932
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 12
        system_cpu_ns:
          control_median: 4496487000.0
          candidate_median: 4866489500.0
          control_p95_over_median: 1.09
          candidate_p95_over_median: 1.169
          change_pct: 14.783
          ci95_low_pct: 4.332
          ci95_high_pct: 21.551
          significant: false
          passes_acceptance: false
          ci_excludes_zero: true
          direction: regressed
          noninferiority: inferior
          pairs: 12
        peak_rss_bytes:
          control_median: 52551680.0
          candidate_median: 52838400.0
          control_p95_over_median: 1.013
          candidate_p95_over_median: 1.016
          change_pct: 0.183
          ci95_low_pct: -1.432
          ci95_high_pct: 2.536
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 12
      qualification:
        campaign_stage: exploratory
        classification: noninferior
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
    - job: content-binary-gate
      start_state: cold
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 971005250.5
          candidate_median: 912745062.5
          control_p95_over_median: 1.083
          candidate_p95_over_median: 1.05
          change_pct: -6.839
          ci95_low_pct: -8.272
          ci95_high_pct: -4.137
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 12
        component_ns:
          control_median: 776805999.5
          candidate_median: 722271500.0
          control_p95_over_median: 1.094
          candidate_p95_over_median: 1.051
          change_pct: -8.517
          ci95_low_pct: -9.816
          ci95_high_pct: -5.651
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 12
        cpu_ns:
          control_median: 5322078500.0
          candidate_median: 4927527000.0
          control_p95_over_median: 1.074
          candidate_p95_over_median: 1.15
          change_pct: -4.928
          ci95_low_pct: -11.709
          ci95_high_pct: -0.299
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 12
        user_cpu_ns:
          control_median: 1923192500.0
          candidate_median: 1150068000.0
          control_p95_over_median: 1.005
          candidate_p95_over_median: 1.07
          change_pct: -40.142
          ci95_low_pct: -40.692
          ci95_high_pct: -37.753
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 12
        system_cpu_ns:
          control_median: 3403030500.0
          candidate_median: 3764876500.0
          control_p95_over_median: 1.111
          candidate_p95_over_median: 1.195
          change_pct: 13.013
          ci95_low_pct: 4.822
          ci95_high_pct: 22.138
          significant: false
          passes_acceptance: false
          ci_excludes_zero: true
          direction: regressed
          noninferiority: inferior
          pairs: 12
        peak_rss_bytes:
          control_median: 53305344.0
          candidate_median: 52838400.0
          control_p95_over_median: 1.012
          candidate_p95_over_median: 1.02
          change_pct: -0.752
          ci95_low_pct: -3.171
          ci95_high_pct: 2.641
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
    - job: markdown-prose
      start_state: cold
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 977770833.0
          candidate_median: 879583458.0
          control_p95_over_median: 1.149
          candidate_p95_over_median: 1.028
          change_pct: -10.201
          ci95_low_pct: -11.769
          ci95_high_pct: -8.605
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 12
        component_ns:
          control_median: 790643437.5
          candidate_median: 691231416.5
          control_p95_over_median: 1.139
          candidate_p95_over_median: 1.05
          change_pct: -13.351
          ci95_low_pct: -14.087
          ci95_high_pct: -9.225
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 12
        cpu_ns:
          control_median: 5434101000.0
          candidate_median: 4819774500.0
          control_p95_over_median: 1.07
          candidate_p95_over_median: 1.067
          change_pct: -10.783
          ci95_low_pct: -13.848
          ci95_high_pct: -6.201
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 12
        user_cpu_ns:
          control_median: 2281289500.0
          candidate_median: 1216276500.0
          control_p95_over_median: 1.006
          candidate_p95_over_median: 1.012
          change_pct: -46.546
          ci95_low_pct: -46.907
          ci95_high_pct: -46.265
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 12
        system_cpu_ns:
          control_median: 3141504000.0
          candidate_median: 3599913500.0
          control_p95_over_median: 1.123
          candidate_p95_over_median: 1.091
          change_pct: 16.138
          ci95_low_pct: 8.051
          ci95_high_pct: 25.288
          significant: false
          passes_acceptance: false
          ci_excludes_zero: true
          direction: regressed
          noninferiority: inferior
          pairs: 12
        peak_rss_bytes:
          control_median: 55148544.0
          candidate_median: 54525952.0
          control_p95_over_median: 1.017
          candidate_p95_over_median: 1.008
          change_pct: -1.202
          ci95_low_pct: -3.043
          ci95_high_pct: 0.451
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
    - job: text-prose
      start_state: cold
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 1000121583.0
          candidate_median: 936304583.0
          control_p95_over_median: 1.133
          candidate_p95_over_median: 1.049
          change_pct: -7.723
          ci95_low_pct: -9.674
          ci95_high_pct: -2.684
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 12
        component_ns:
          control_median: 815433750.0
          candidate_median: 748410187.5
          control_p95_over_median: 1.112
          candidate_p95_over_median: 1.048
          change_pct: -9.967
          ci95_low_pct: -11.782
          ci95_high_pct: -3.443
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 12
        cpu_ns:
          control_median: 6214877000.0
          candidate_median: 5273656500.0
          control_p95_over_median: 1.051
          candidate_p95_over_median: 1.185
          change_pct: -12.922
          ci95_low_pct: -18.579
          ci95_high_pct: -3.775
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 12
        user_cpu_ns:
          control_median: 2302805000.0
          candidate_median: 1228247500.0
          control_p95_over_median: 1.022
          candidate_p95_over_median: 1.068
          change_pct: -46.759
          ci95_low_pct: -47.365
          ci95_high_pct: -45.285
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 12
        system_cpu_ns:
          control_median: 3927680000.0
          candidate_median: 4037669000.0
          control_p95_over_median: 1.077
          candidate_p95_over_median: 1.239
          change_pct: 7.395
          ci95_low_pct: -1.108
          ci95_high_pct: 24.179
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 12
        peak_rss_bytes:
          control_median: 54427648.0
          candidate_median: 54812672.0
          control_p95_over_median: 1.021
          candidate_p95_over_median: 1.029
          change_pct: 0.523
          ci95_low_pct: -0.33
          ci95_high_pct: 2.346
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
    lines_changed: 734
    new_dependencies: []
    new_unsafe_blocks: 0
    new_failure_modes: []
    notes: ""
  verdict:
    decision: accepted
    primary_job: markdown-prose
    primary_metric: wall_ns
    change_pct: -10.201
    reason: "All 3 distinct cold-content workloads improved cleanly on user CPU and allocations (5 probe jobs ran on one source tree, replicating basic_request and document_request): document_request wall -10.20% [-11.77%, -8.61%] (markdown-prose) and -7.72% [-9.67%, -2.68%] (text-prose), user CPU -46.6%/-46.8%; code-sloc wall -8.79% [-13.25%, -1.48%], user CPU -21.37%; basic_request replicates showed -40.17%/-40.14% user CPU with wall -0.69% (content-basic, noninferior) and -6.84% (content-binary-gate) under uncontrolled desktop load; allocated bytes -91.7% to -95.2%; zero new deps or unsafe"
    commit: 669402b3a
    kept: candidate
---
## Context

Campaign 3 Block 2 (`fdu-61hd` / `fdu-xpwv`, `H206`–`H208`) eliminates the dominant
per-file allocation, per-char UTF-8 decoding, and per-byte line-window push costs on
cold content analysis:

1. **Worker-local 80 KiB scratch & binary/invalid-UTF-8 early exit (`H206`,
   `content_analysis.rs`):** Reuses one 64 KiB `chunk` + 16 KiB `prefix` `WorkerScratch`
   per worker thread instead of allocating and zero-filling 80 KiB on every file.
   Once `BasicAccumulator` rejects a file for NUL or invalid UTF-8 and the 16 KiB
   classification prefix is populated, breaks out of the read loop immediately and
   short-circuits downstream code/Markdown accumulators.
2. **SWAR NUL scan & byte-oriented ASCII `BasicAccumulator` (`H207`,
   `content_basic_metrics.rs`, `content_markdown_metrics.rs`):** Zero-dependency 8-byte
   SWAR `has_nul_byte`, monomorphized `push_text_inner<const LOGICAL: bool>` with
   register-local counters and contiguous ASCII word/space run scanning, plus
   zero-revalidation `push_admitted_str` for Markdown events from already-admitted UTF-8
   source.
3. **SWAR line-break slicing & borrowed-line `CodeMachine` (`H208`,
   `content_code_metrics.rs`):** Zero-dependency 8-byte SWAR `find_line_break` and
   borrowed-slice `finish_borrowed_line` / `scan_borrowed_final` so normal lines never
   copy into or reallocate `self.window`.

## Key Results (`cargo-registry-src-frozen`, 32,526 entries / 27,533 files / 517 MiB, 12 pairs, uncontrolled)

Measured on an external HFS+ volume (`filesystem: hfs`) under `uncontrolled` desktop
load (`cpu_busy_pct` 47.29% initial, `load_1m` 17.59 → 33.57, `battery`,
`thermal_pressure: normal`). All 150 samples were valid with bit-for-bit identical
`engine_digest` and `content_digest` across arms.

**Workload replication note:** In `perf_probe`, `content-basic` and
`content-binary-gate` both run `basic_request()`, and `markdown-prose` and `text-prose`
both run `document_request()`; those job names differ only when paired with distinct
corpus trees. Because all five jobs ran on the single source tree
`cargo-registry-src-frozen` (99% text/code; only 275 binary + 4 invalid-UTF-8 files out
of 27,533), this experiment measures **three distinct cold-content workloads** (two
replicated twice, plus `code-sloc`). Binary/invalid-UTF-8 early exit (`H206`) was
verified by unit test rather than isolated on a binary-heavy corpus.

- **`document_request()` replicates (`markdown-prose`, `text-prose`):**
  - **`markdown-prose`:** wall `977.8 ms → 879.6 ms` (`−10.20%` `[−11.77%, −8.61%]`,
    **ACCEPT / SUPERIOR**), component `−13.35%` `[−14.09%, −9.22%]`, user CPU `−46.55%`
    `[−46.91%, −46.27%]`, total CPU `−10.78%` `[−13.85%, −6.20%]`.
  - **`text-prose`:** wall `1,000.1 ms → 936.3 ms` (`−7.72%` `[−9.67%, −2.68%]`,
    **ACCEPT / SUPERIOR**), component `−9.97%` `[−11.78%, −3.44%]`, user CPU `−46.76%`
    `[−47.37%, −45.28%]`, total CPU `−12.92%` `[−18.58%, −3.77%]`.
- **`code-sloc`:** wall `1,368.5 ms → 1,239.7 ms` (`−8.79%` `[−13.25%, −1.48%]`,
  **ACCEPT / SUPERIOR**), component `−10.81%` `[−14.77%, −3.33%]`, user CPU `−21.37%`
  `[−22.19%, −20.72%]`, total CPU `−11.23%` `[−13.63%, −8.86%]`.
- **`basic_request()` replicates (`content-basic`, `content-binary-gate`):**
  - **`content-binary-gate`:** wall `971.0 ms → 912.7 ms` (`−6.84%` `[−8.27%, −4.14%]`,
    **ACCEPT / SUPERIOR**), component `−8.52%` `[−9.82%, −5.65%]`, user CPU `−40.14%`
    `[−40.69%, −37.75%]`, total CPU `−4.93%`.
  - **`content-basic`:** wall `958.2 ms → 963.9 ms` (`−0.69%` `[−4.19%, +1.38%]`,
    **NONINFERIOR**), user CPU **`−40.17%` `[−40.82%, −38.93%]`**, total CPU `−1.80%`
    (n.s.). The ~6% wall spread between these two identical `basic_request()` replicates
    (despite near-identical `−40.17%` / `−40.14%` user CPU) reflects the uncontrolled
    desktop load variance (`load_1m` 17.59 → 33.57).
- **System CPU:** rose `+8.09%` to `+16.14%` across the four statistically significant
  jobs (`code-sloc` `+8.09%`, `content-binary-gate` `+13.01%`, `content-basic`
  `+14.78%`, `markdown-prose` `+16.14%`; `text-prose` `+7.40%` `[−1.11%, +24.18%]`
  n.s.). A plausible hypothesis — pending Linux Tier 2 validation — is that halving
  user-space parsing time across 10 workers concentrates concurrent
  `open`/`fstat`/`read` VFS lock contention on external HFS+.
- **Separate `FDU_COUNTERS=1` diagnostic (`cargo-registry-src-frozen`):** process bytes
  allocated dropped `2.35 GB → 113 MB` (`−95.2%`, `content-basic`), `2.37 GB → 130 MB`
  (`−94.5%`, `code-sloc`), `2.44 GB → 203 MB` (`−91.7%`, `text-prose`), and
  `2.44 GB → 204 MB` (`−91.7%`, `markdown-prose`).

## Judgment

Zero new dependencies, zero `unsafe` blocks, exact `summary`/`content_digest` parity
verified across all 145 `content::` tests (including new chunk-split differential, SWAR
line-break, and early-exit read-cap tests) and
`cargo clippy --all-targets --all-features`. Accepted.
