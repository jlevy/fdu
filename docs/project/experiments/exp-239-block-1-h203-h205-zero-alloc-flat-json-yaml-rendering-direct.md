---
title: "Block 1 (H203-H205): zero-alloc flat/JSON/YAML rendering, direct TreeFold file folding, and snapshot stream optimizations"
softschema:
  contract: fdu.performance:Experiment/v1
  schema: experiment.schema.yaml
  envelope: experiment
  status: enforced
experiment:
  id: exp-239
  title: "Block 1 (H203-H205): zero-alloc flat/JSON/YAML rendering, direct TreeFold file folding, and snapshot stream optimizations"
  date: "2026-12-23"
  hypotheses:
    - H203
    - H204
    - H205
  subject:
    tree_label: rustup-toolchains
    tree_root_id: 36ce9b22af9a6164721fc2d04580d7da220ffb0de00e0a1c0cac4fd9e9cc21b6
    tree_engine_digest: c22aa6aa23c50227807c25a67fb3b48418cfab1448eb904801a0331e3a78f6e8
    tree_provenance: "The rustup toolchain store for this machine's installed toolchains. Shape depends on which toolchains and targets are installed, so it is not a recipe another machine can follow to the same tree."
    tree_reconstructible: false
    tree_entries: 78353
    tree_directories: 3527
    tree_files: 74826
    tree_symlinks: 0
    tree_apparent_bytes: 5615849687
    tree_allocated_bytes: 5846167552
    tree_max_depth: 17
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
    control: "v0.8.0 @ 016c41dde (probe 0ea0f9518)"
    candidate: "Block 1 commit 114ce88f7 (zero-alloc flat/JSON/YAML emit, direct add_file, buffered snapshot stream)"
    control_binary:
      name: control
      sha256: 3f9f251cdb37e5c1803fcd224786e62d9706afb98a4c511da1b11a20db31362b
      size_bytes: 4306768
      args: []
    candidate_binary:
      name: candidate
      sha256: 628acf5977a7492dfa222072ac1fcca06b1b665e9bfdbbcecc513c3a4ca3e4f3
      size_bytes: 4323296
      args: []
    toolchain: rustc 1.100.0 (0ef1bc386 2026-11-09)
    build_profile: release
    campaign_stage: exploratory
    confidence_interval: paired-bootstrap-median-95-v1
    stopping_rule: fixed-N-no-optional-stopping-v1
    run_artifact: docs/project/experiments/evidence/exp-239/run.json.gz
  results:
    - job: cold-scan-index
      start_state: cold
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 586837854.0
          candidate_median: 635681250.0
          control_p95_over_median: 1.158
          candidate_p95_over_median: 1.134
          change_pct: 7.063
          ci95_low_pct: -0.359
          ci95_high_pct: 13.691
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 12
        component_ns:
          control_median: 227135792.0
          candidate_median: 225355146.0
          control_p95_over_median: 1.08
          candidate_p95_over_median: 1.182
          change_pct: 4.214
          ci95_low_pct: -7.464
          ci95_high_pct: 16.929
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 12
        cpu_ns:
          control_median: 1148287000.0
          candidate_median: 1145746500.0
          control_p95_over_median: 1.067
          candidate_p95_over_median: 1.133
          change_pct: 3.124
          ci95_low_pct: -3.599
          ci95_high_pct: 9.74
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 12
        user_cpu_ns:
          control_median: 395517500.0
          candidate_median: 393921500.0
          control_p95_over_median: 1.013
          candidate_p95_over_median: 1.042
          change_pct: -0.434
          ci95_low_pct: -1.392
          ci95_high_pct: 1.072
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 12
        system_cpu_ns:
          control_median: 753409000.0
          candidate_median: 742313000.0
          control_p95_over_median: 1.1
          candidate_p95_over_median: 1.219
          change_pct: 4.601
          ci95_low_pct: -5.025
          ci95_high_pct: 15.459
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 12
        peak_rss_bytes:
          control_median: 29966336.0
          candidate_median: 30744576.0
          control_p95_over_median: 1.045
          candidate_p95_over_median: 1.019
          change_pct: 3.402
          ci95_low_pct: -1.135
          ci95_high_pct: 7.435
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
          peak_rss_bytes: inconclusive
          system_cpu_ns: within-limit
          voluntary_context_switches: inconclusive
        policy_stable: null
        policy_rule: null
    - job: cold-snapshot-save
      start_state: cold
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 548516333.5
          candidate_median: 536948187.5
          control_p95_over_median: 1.097
          candidate_p95_over_median: 1.139
          change_pct: -1.806
          ci95_low_pct: -7.777
          ci95_high_pct: 3.964
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 12
        component_ns:
          control_median: 34888583.5
          candidate_median: 32612104.5
          control_p95_over_median: 1.036
          candidate_p95_over_median: 1.095
          change_pct: -0.449
          ci95_low_pct: -8.304
          ci95_high_pct: 0.733
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 12
        cpu_ns:
          control_median: 1138531000.0
          candidate_median: 1132312000.0
          control_p95_over_median: 1.092
          candidate_p95_over_median: 1.147
          change_pct: 2.086
          ci95_low_pct: -5.801
          ci95_high_pct: 7.688
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 12
        user_cpu_ns:
          control_median: 376668500.0
          candidate_median: 371700000.0
          control_p95_over_median: 1.023
          candidate_p95_over_median: 1.036
          change_pct: -0.49
          ci95_low_pct: -2.428
          ci95_high_pct: 0.257
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 12
        system_cpu_ns:
          control_median: 757790000.0
          candidate_median: 758502500.0
          control_p95_over_median: 1.163
          candidate_p95_over_median: 1.221
          change_pct: 3.935
          ci95_low_pct: -8.312
          ci95_high_pct: 12.836
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 12
        peak_rss_bytes:
          control_median: 38117376.0
          candidate_median: 36831232.0
          control_p95_over_median: 1.035
          candidate_p95_over_median: 1.05
          change_pct: -3.163
          ci95_low_pct: -7.889
          ci95_high_pct: 0.418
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
    - job: default-tree
      start_state: warm
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 212986937.5
          candidate_median: 215600625.5
          control_p95_over_median: 1.235
          candidate_p95_over_median: 1.061
          change_pct: 1.278
          ci95_low_pct: -1.815
          ci95_high_pct: 14.557
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 12
        component_ns:
          control_median: 200189791.5
          candidate_median: 202095583.5
          control_p95_over_median: 1.231
          candidate_p95_over_median: 1.075
          change_pct: 3.085
          ci95_low_pct: -3.13
          ci95_high_pct: 14.077
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 12
        cpu_ns:
          control_median: 762307000.0
          candidate_median: 858676500.0
          control_p95_over_median: 1.146
          candidate_p95_over_median: 1.098
          change_pct: 9.557
          ci95_low_pct: -1.893
          ci95_high_pct: 21.796
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 12
        user_cpu_ns:
          control_median: 63947000.0
          candidate_median: 63712500.0
          control_p95_over_median: 1.028
          candidate_p95_over_median: 1.021
          change_pct: -1.146
          ci95_low_pct: -2.911
          ci95_high_pct: 1.2
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 12
        system_cpu_ns:
          control_median: 698864000.0
          candidate_median: 795723000.0
          control_p95_over_median: 1.159
          candidate_p95_over_median: 1.108
          change_pct: 10.463
          ci95_low_pct: -1.87
          ci95_high_pct: 23.719
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 12
        peak_rss_bytes:
          control_median: 14270464.0
          candidate_median: 15368192.0
          control_p95_over_median: 1.124
          candidate_p95_over_median: 1.216
          change_pct: 7.223
          ci95_low_pct: -4.516
          ci95_high_pct: 23.883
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
          voluntary_context_switches: within-limit
        policy_stable: null
        policy_rule: null
    - job: render-json
      start_state: cold
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 1466662958.5
          candidate_median: 1396051770.5
          control_p95_over_median: 1.087
          candidate_p95_over_median: 1.05
          change_pct: -5.721
          ci95_low_pct: -7.252
          ci95_high_pct: -3.658
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 12
        component_ns:
          control_median: 340248833.5
          candidate_median: 273050979.0
          control_p95_over_median: 1.16
          candidate_p95_over_median: 1.114
          change_pct: -21.083
          ci95_low_pct: -24.937
          ci95_high_pct: -15.497
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 12
        cpu_ns:
          control_median: 1906291500.0
          candidate_median: 1895253500.0
          control_p95_over_median: 1.105
          candidate_p95_over_median: 1.117
          change_pct: -0.935
          ci95_low_pct: -4.619
          ci95_high_pct: 2.334
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 12
        user_cpu_ns:
          control_median: 1188101500.0
          candidate_median: 1154724500.0
          control_p95_over_median: 1.029
          candidate_p95_over_median: 1.009
          change_pct: -3.181
          ci95_low_pct: -5.432
          ci95_high_pct: -2.516
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 12
        system_cpu_ns:
          control_median: 719928500.0
          candidate_median: 750920500.0
          control_p95_over_median: 1.175
          candidate_p95_over_median: 1.267
          change_pct: 1.526
          ci95_low_pct: -6.22
          ci95_high_pct: 17.441
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 12
        peak_rss_bytes:
          control_median: 139427840.0
          candidate_median: 140148736.0
          control_p95_over_median: 1.012
          candidate_p95_over_median: 1.014
          change_pct: 0.648
          ci95_low_pct: -0.603
          ci95_high_pct: 1.558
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
    - job: render-long
      start_state: cold
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 889914313.0
          candidate_median: 635242041.5
          control_p95_over_median: 1.265
          candidate_p95_over_median: 1.203
          change_pct: -28.456
          ci95_low_pct: -31.402
          ci95_high_pct: -24.815
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 12
        component_ns:
          control_median: 232282687.5
          candidate_median: 17539937.5
          control_p95_over_median: 1.481
          candidate_p95_over_median: 1.157
          change_pct: -92.794
          ci95_low_pct: -93.386
          ci95_high_pct: -92.457
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 12
        cpu_ns:
          control_median: 1134033500.0
          candidate_median: 918108500.0
          control_p95_over_median: 1.051
          candidate_p95_over_median: 1.045
          change_pct: -20.059
          ci95_low_pct: -23.089
          ci95_high_pct: -15.434
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 12
        user_cpu_ns:
          control_median: 686160000.0
          candidate_median: 483038000.0
          control_p95_over_median: 1.029
          candidate_p95_over_median: 1.013
          change_pct: -30.033
          ci95_low_pct: -30.862
          ci95_high_pct: -28.512
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 12
        system_cpu_ns:
          control_median: 443751000.0
          candidate_median: 429093000.0
          control_p95_over_median: 1.068
          candidate_p95_over_median: 1.111
          change_pct: -4.86
          ci95_low_pct: -8.515
          ci95_high_pct: 4.252
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 12
        peak_rss_bytes:
          control_median: 138625024.0
          candidate_median: 139337728.0
          control_p95_over_median: 1.009
          candidate_p95_over_median: 1.012
          change_pct: 0.66
          ci95_low_pct: -0.536
          ci95_high_pct: 1.512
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
    - job: render-paths
      start_state: cold
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 813243166.0
          candidate_median: 636862750.0
          control_p95_over_median: 1.082
          candidate_p95_over_median: 1.064
          change_pct: -23.348
          ci95_low_pct: -25.796
          ci95_high_pct: -19.281
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 12
        component_ns:
          control_median: 211431791.5
          candidate_median: 12249333.5
          control_p95_over_median: 1.064
          candidate_p95_over_median: 1.084
          change_pct: -94.107
          ci95_low_pct: -94.481
          ci95_high_pct: -93.899
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 12
        cpu_ns:
          control_median: 1102577500.0
          candidate_median: 916682500.0
          control_p95_over_median: 1.034
          candidate_p95_over_median: 1.086
          change_pct: -17.805
          ci95_low_pct: -18.848
          ci95_high_pct: -11.504
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 12
        user_cpu_ns:
          control_median: 660854500.0
          candidate_median: 477344000.0
          control_p95_over_median: 1.008
          candidate_p95_over_median: 1.016
          change_pct: -27.995
          ci95_low_pct: -28.218
          ci95_high_pct: -27.193
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 12
        system_cpu_ns:
          control_median: 443934500.0
          candidate_median: 437477500.0
          control_p95_over_median: 1.068
          candidate_p95_over_median: 1.192
          change_pct: -2.422
          ci95_low_pct: -4.837
          ci95_high_pct: 10.756
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 12
        peak_rss_bytes:
          control_median: 137781248.0
          candidate_median: 138067968.0
          control_p95_over_median: 1.013
          candidate_p95_over_median: 1.017
          change_pct: 0.082
          ci95_low_pct: -1.166
          ci95_high_pct: 1.345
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
    - job: render-yaml
      start_state: cold
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 1659421021.0
          candidate_median: 1552230500.0
          control_p95_over_median: 1.053
          candidate_p95_over_median: 1.106
          change_pct: -8.101
          ci95_low_pct: -10.824
          ci95_high_pct: 1.421
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 12
        component_ns:
          control_median: 412419896.5
          candidate_median: 296620646.5
          control_p95_over_median: 1.052
          candidate_p95_over_median: 1.12
          change_pct: -28.244
          ci95_low_pct: -31.202
          ci95_high_pct: -21.798
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 12
        cpu_ns:
          control_median: 2246277000.0
          candidate_median: 2107595000.0
          control_p95_over_median: 1.041
          candidate_p95_over_median: 1.036
          change_pct: -7.427
          ci95_low_pct: -9.098
          ci95_high_pct: -3.078
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 12
        user_cpu_ns:
          control_median: 1332535000.0
          candidate_median: 1224119000.0
          control_p95_over_median: 1.024
          candidate_p95_over_median: 1.031
          change_pct: -7.435
          ci95_low_pct: -9.662
          ci95_high_pct: -6.005
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 12
        system_cpu_ns:
          control_median: 938730000.0
          candidate_median: 878037500.0
          control_p95_over_median: 1.046
          candidate_p95_over_median: 1.091
          change_pct: -5.44
          ci95_low_pct: -8.613
          ci95_high_pct: 2.193
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 12
        peak_rss_bytes:
          control_median: 140173312.0
          candidate_median: 140156928.0
          control_p95_over_median: 1.011
          candidate_p95_over_median: 1.009
          change_pct: 0.199
          ci95_low_pct: -0.233
          ci95_high_pct: 0.618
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
    - job: warm-snapshot-load
      start_state: warm
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 445121729.0
          candidate_median: 427919354.0
          control_p95_over_median: 1.05
          candidate_p95_over_median: 1.067
          change_pct: -4.056
          ci95_low_pct: -8.282
          ci95_high_pct: 2.005
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 12
        component_ns:
          control_median: 137348854.0
          candidate_median: 123820104.5
          control_p95_over_median: 1.081
          candidate_p95_over_median: 1.18
          change_pct: -6.497
          ci95_low_pct: -14.703
          ci95_high_pct: 1.33
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 12
        cpu_ns:
          control_median: 416048000.0
          candidate_median: 400390500.0
          control_p95_over_median: 1.02
          candidate_p95_over_median: 1.02
          change_pct: -3.521
          ci95_low_pct: -4.989
          ci95_high_pct: -1.487
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 12
        user_cpu_ns:
          control_median: 401076500.0
          candidate_median: 388169000.0
          control_p95_over_median: 1.024
          candidate_p95_over_median: 1.026
          change_pct: -2.592
          ci95_low_pct: -4.467
          ci95_high_pct: -1.204
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: noninferior
          pairs: 12
        system_cpu_ns:
          control_median: 12705500.0
          candidate_median: 11270500.0
          control_p95_over_median: 1.261
          candidate_p95_over_median: 1.262
          change_pct: -13.697
          ci95_low_pct: -23.313
          ci95_high_pct: -4.099
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 12
        blocked_ns:
          control_median: 31326166.5
          candidate_median: 25541708.5
          control_p95_over_median: 1.484
          candidate_p95_over_median: 2.407
          change_pct: -27.649
          ci95_low_pct: -51.467
          ci95_high_pct: 67.209
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 12
        peak_rss_bytes:
          control_median: 32358400.0
          candidate_median: 32276480.0
          control_p95_over_median: 1.003
          candidate_p95_over_median: 1.005
          change_pct: -0.177
          ci95_low_pct: -0.631
          ci95_high_pct: 0.025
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
  reference_tools: []
  complexity:
    lines_changed: 706
    new_dependencies: []
    new_unsafe_blocks: 0
    new_failure_modes: []
    notes: ""
  verdict:
    decision: accepted
    primary_job: render-paths
    primary_metric: wall_ns
    change_pct: -23.348
    reason: "render-paths wall -23.35% [-25.80%, -19.28%] and component -94.11% (17.3x), render-long wall -28.46% and component -92.79% (13.2x), render-json wall -5.72% and component -21.08%, render-yaml component -28.24%, warm-snapshot-load sys CPU -13.70%; zero new deps or unsafe"
    commit: 114ce88f7
    kept: candidate
---
## Context

Campaign 3 Block 1 (`fdu-xgyv`, `H203`–`H205`) targets three mechanical allocation and
buffering bottlenecks exposed by the `v0.8.0` `FDU_COUNTERS=1` audit:

1. **Flat path & long rendering (`H203`, `report_format.rs`):** `flat_path` previously
   allocated a single-element `Vec<char>` per non-control character (~90 heap
   allocations per row, making `--format paths` 2.3× slower than pretty JSON in the
   `exp-237` baseline), and `--format long` allocated 5 `String`s per row in
   `human_bytes`/`human_age`. Replaced with bulk-run `write_flat_path<W: fmt::Write>`
   streaming through `IoFmt` plus stack-buffered `format_grouped_u128`,
   `format_human_bytes_into`, and `format_human_age_into`.
2. **JSON/YAML serialization (`H204`, `emit.rs`, `emit_scalar.rs`, `emit_json.rs`,
   `emit_yaml.rs`):** Added a 4 KiB write buffer to `IoFmt` (heap-backed so Windows’s 64
   KiB `deep-render` thread stack stays bounded), zero-alloc case-insensitive
   `is_yaml11_reserved` (eliminating `value.to_ascii_lowercase()` per YAML string),
   bulk-run `write_json_string`, chunked `write_indent`, and stack integer formatters.
3. **TreeFold file folding & snapshot streaming (`H205`, `index.rs`, `snapshot.rs`):**
   Added `InternedPartitionRollUp::add_file_direct` to avoid building temporary
   `InternedRollUp` and empty `BTreeMap` instances per file; pre-sized `snapshot::save`
   record/byte buffers; inverted
   `BufReader::with_capacity(64 KiB, Crc32cReader::new(...))`, bulk-read 48-byte
   `Attrs`, and used single-alloc `OsStringExt::from_vec` on Unix.

## Key Results (`rustup-toolchains`, 78,353 entries, 12 interleaved pairs, uncontrolled)

Measured under heavy `uncontrolled` desktop load (`cpu_busy_pct` 79.4% initial,
`load_1m` 17.13 → 21.67, `load_15m` 56.10 → 48.62) with a mid-run power transition
(`battery` → `AC`). All 240 timed/warmup samples were valid with identical
`engine_digest` and `snapshot_bytes` across arms.

- **`render-paths`:** component `211.4 ms → 12.2 ms` (`−94.11%` `[−94.48%, −93.90%]`,
  **17.3× faster**), wall `813.2 ms → 636.9 ms` (`−23.35%` `[−25.80%, −19.28%]`,
  **ACCEPT / SUPERIOR**), user CPU `−28.00%` `[−28.22%, −27.19%]`.
- **`render-long`:** component `232.3 ms → 17.5 ms` (`−92.79%` `[−93.39%, −92.46%]`,
  **13.2× faster**), wall `889.9 ms → 635.2 ms` (`−28.46%` `[−31.40%, −24.82%]`,
  **ACCEPT**), user CPU `−30.03%` `[−30.86%, −28.51%]`.
- **`render-yaml`:** component `412.4 ms → 296.6 ms` (`−28.24%` `[−31.20%, −21.80%]`),
  user CPU `−7.43%` `[−9.66%, −6.00%]`, wall `−8.10%` `[−10.82%, +1.42%]` (n.s. under
  shared walk noise).
- **`render-json`:** component `340.2 ms → 273.1 ms` (`−21.08%` `[−24.94%, −15.50%]`),
  wall `−5.72%` `[−7.25%, −3.66%]` (**ACCEPT**), user CPU `−3.18%` `[−5.43%, −2.52%]`.
- **`warm-snapshot-load`:** system CPU `−13.70%` `[−23.31%, −4.10%]`, total CPU `−3.52%`
  `[−4.99%, −1.49%]`, component `−6.50%` `[−14.70%, +1.33%]` (n.s., medians
  `137.3 ms → 123.8 ms`), wall `−4.06%` `[−8.28%, +2.00%]` (n.s.).
- **`cold-snapshot-save`:** peak RSS `−3.16%` `[−7.89%, +0.42%]` (n.s.), paired
  component `−0.45%` `[−8.30%, +0.73%]` (n.s., unpaired medians `34.9 ms → 32.6 ms`),
  wall `−1.81%` `[−7.78%, +3.96%]` (n.s.).
- **Guardrails (`default-tree`, `cold-scan-index`):** `user_cpu_ns` was noninferior
  (`−1.15%` `[−2.91%, +1.20%]` and `−0.43%` `[−1.39%, +1.07%]`); wall (`+1.28%`
  `[−1.81%, +14.56%]`, `+7.06%` `[−0.36%, +13.69%]`) and peak RSS (`+7.22%`
  `[−4.52%, +23.88%]`, `+3.40%` `[−1.14%, +7.43%]`) were inconclusive under the heavy
  uncontrolled host load and mid-run `battery` → `AC` shift.
- **Separate `FDU_COUNTERS=1` diagnostic (`cargo-registry-src-frozen`, 32,526
  entries):** component bytes allocated dropped `16.29 MB → 0 B` (`render-paths`),
  `18.41 MB → 0 B` (`render-long`), and `8.55 MB → 917 B` (`render-yaml`).

## Judgment

Zero new dependencies, zero `unsafe` blocks, byte-identical output verified across the
full `fdu-core` test suite, golden corpus, Python CLI parity, and `make cross-lint`,
with 13–17× flat rendering and 21–28% machine serialization wins.
Accepted.
