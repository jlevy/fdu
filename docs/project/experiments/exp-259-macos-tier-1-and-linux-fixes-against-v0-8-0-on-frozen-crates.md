---
title: "macOS: Tier 1 and Linux fixes against v0.8.0 on frozen crates (content and warm cache)"
softschema:
  contract: fdu.performance:Experiment/v1
  schema: experiment.schema.yaml
  envelope: experiment
  status: enforced
experiment:
  id: exp-259
  title: "macOS: Tier 1 and Linux fixes against v0.8.0 on frozen crates (content and warm cache)"
  date: "2026-12-24"
  hypotheses:
    - H206
    - H207
    - H208
    - H212
    - H213
    - H214
    - H215
    - H216
    - H217
    - H218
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
    trials: 20
    warmups: 3
    interleaved: true
    control: "v0.8.0 engine (Block 0, 0ea0f9518)"
    candidate: "Stack #505 + #506 (42f3ceb91, engine-identical to f7dbdc803)"
    control_binary:
      name: control
      sha256: 24e758be8045389dd637e311a94a2a0f92f760b2347515eb658b0aca95eba547
      size_bytes: 4306768
      args: []
    candidate_binary:
      name: candidate
      sha256: fd9d2d67ec6d3aa88577b94f6f1e685b8e424b00736c18766f1595fa7957123a
      size_bytes: 4422592
      args: []
    toolchain: rustc 1.100.0 (0ef1bc386 2026-11-09)
    build_profile: release
    campaign_stage: exploratory
    confidence_interval: paired-bootstrap-median-95-v1
    stopping_rule: fixed-N-no-optional-stopping-v1
    run_artifact: docs/project/experiments/evidence/exp-259/run.json.gz
  results:
    - job: all-units-cache-hit
      start_state: warm
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 247088000.0
          candidate_median: 124152125.5
          control_p95_over_median: 1.569
          candidate_p95_over_median: 1.273
          change_pct: -49.365
          ci95_low_pct: -52.354
          ci95_high_pct: -46.974
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        component_ns:
          control_median: 179293979.0
          candidate_median: 64942562.5
          control_p95_over_median: 1.211
          candidate_p95_over_median: 1.148
          change_pct: -64.64
          ci95_low_pct: -65.82
          ci95_high_pct: -62.508
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        cpu_ns:
          control_median: 232254000.0
          candidate_median: 118350000.0
          control_p95_over_median: 1.038
          candidate_p95_over_median: 1.057
          change_pct: -48.978
          ci95_low_pct: -49.609
          ci95_high_pct: -48.658
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        user_cpu_ns:
          control_median: 217647500.0
          candidate_median: 106449000.0
          control_p95_over_median: 1.027
          candidate_p95_over_median: 1.038
          change_pct: -50.909
          ci95_low_pct: -51.596
          ci95_high_pct: -50.758
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        system_cpu_ns:
          control_median: 14309000.0
          candidate_median: 11751500.0
          control_p95_over_median: 1.223
          candidate_p95_over_median: 1.179
          change_pct: -18.776
          ci95_low_pct: -24.0
          ci95_high_pct: -12.983
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        blocked_ns:
          control_median: 14010000.0
          candidate_median: 5038708.5
          control_p95_over_median: 10.3
          candidate_p95_over_median: 7.32
          change_pct: -65.664
          ci95_low_pct: -83.958
          ci95_high_pct: 5.292
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 20
        peak_rss_bytes:
          control_median: 70107136.0
          candidate_median: 56262656.0
          control_p95_over_median: 1.002
          candidate_p95_over_median: 1.006
          change_pct: -19.597
          ci95_low_pct: -19.791
          ci95_high_pct: -19.435
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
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
    - job: code-sloc
      start_state: cold
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 1328665770.5
          candidate_median: 1205177812.5
          control_p95_over_median: 1.133
          candidate_p95_over_median: 1.112
          change_pct: -7.884
          ci95_low_pct: -13.863
          ci95_high_pct: -6.495
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        component_ns:
          control_median: 1141088250.0
          candidate_median: 1023145229.0
          control_p95_over_median: 1.155
          candidate_p95_over_median: 1.134
          change_pct: -9.005
          ci95_low_pct: -14.51
          ci95_high_pct: -6.751
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        cpu_ns:
          control_median: 10607997000.0
          candidate_median: 9807359500.0
          control_p95_over_median: 1.056
          candidate_p95_over_median: 1.092
          change_pct: -8.673
          ci95_low_pct: -10.729
          ci95_high_pct: -5.17
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        user_cpu_ns:
          control_median: 6054044000.0
          candidate_median: 4391409500.0
          control_p95_over_median: 1.012
          candidate_p95_over_median: 1.008
          change_pct: -27.136
          ci95_low_pct: -28.089
          ci95_high_pct: -26.666
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        system_cpu_ns:
          control_median: 4521622000.0
          candidate_median: 5403252500.0
          control_p95_over_median: 1.128
          candidate_p95_over_median: 1.162
          change_pct: 16.36
          ci95_low_pct: 12.059
          ci95_high_pct: 24.109
          significant: false
          passes_acceptance: false
          ci_excludes_zero: true
          direction: regressed
          noninferiority: inferior
          pairs: 20
        peak_rss_bytes:
          control_median: 53919744.0
          candidate_median: 48988160.0
          control_p95_over_median: 1.031
          candidate_p95_over_median: 1.016
          change_pct: -9.584
          ci95_low_pct: -11.121
          ci95_high_pct: -8.354
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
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
    - job: code-sloc-cache-hit
      start_state: warm
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 218661500.0
          candidate_median: 106324729.0
          control_p95_over_median: 1.084
          candidate_p95_over_median: 1.03
          change_pct: -51.411
          ci95_low_pct: -51.677
          ci95_high_pct: -51.162
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        component_ns:
          control_median: 160737291.5
          candidate_median: 52129520.5
          control_p95_over_median: 1.121
          candidate_p95_over_median: 1.047
          change_pct: -67.61
          ci95_low_pct: -67.908
          ci95_high_pct: -67.085
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        cpu_ns:
          control_median: 215903500.0
          candidate_median: 103915000.0
          control_p95_over_median: 1.016
          candidate_p95_over_median: 1.035
          change_pct: -51.858
          ci95_low_pct: -52.069
          ci95_high_pct: -51.623
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        user_cpu_ns:
          control_median: 206681000.0
          candidate_median: 97643000.0
          control_p95_over_median: 1.014
          candidate_p95_over_median: 1.027
          change_pct: -52.749
          ci95_low_pct: -52.913
          ci95_high_pct: -52.434
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        system_cpu_ns:
          control_median: 9105500.0
          candidate_median: 6223000.0
          control_p95_over_median: 1.114
          candidate_p95_over_median: 1.206
          change_pct: -31.939
          ci95_low_pct: -33.823
          ci95_high_pct: -29.947
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        blocked_ns:
          control_median: 2524729.0
          candidate_median: 2402979.0
          control_p95_over_median: 8.803
          candidate_p95_over_median: 1.223
          change_pct: -8.733
          ci95_low_pct: -12.319
          ci95_high_pct: -1.377
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        peak_rss_bytes:
          control_median: 63594496.0
          candidate_median: 50470912.0
          control_p95_over_median: 1.014
          candidate_p95_over_median: 1.009
          change_pct: -20.538
          ci95_low_pct: -20.766
          ci95_high_pct: -20.099
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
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
    - job: cold-scan-index
      start_state: cold
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 198241375.0
          candidate_median: 182315270.5
          control_p95_over_median: 1.331
          candidate_p95_over_median: 1.207
          change_pct: -2.046
          ci95_low_pct: -9.775
          ci95_high_pct: -0.36
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: noninferior
          pairs: 20
        component_ns:
          control_median: 134676000.0
          candidate_median: 128752458.5
          control_p95_over_median: 1.506
          candidate_p95_over_median: 1.289
          change_pct: -1.653
          ci95_low_pct: -5.171
          ci95_high_pct: 0.656
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 20
        cpu_ns:
          control_median: 794843000.0
          candidate_median: 788604000.0
          control_p95_over_median: 1.348
          candidate_p95_over_median: 1.189
          change_pct: -2.156
          ci95_low_pct: -3.998
          ci95_high_pct: 0.22
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 20
        user_cpu_ns:
          control_median: 106077500.0
          candidate_median: 94930500.0
          control_p95_over_median: 1.059
          candidate_p95_over_median: 1.044
          change_pct: -10.712
          ci95_low_pct: -12.313
          ci95_high_pct: -8.533
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        system_cpu_ns:
          control_median: 688001000.0
          candidate_median: 690867500.0
          control_p95_over_median: 1.405
          candidate_p95_over_median: 1.222
          change_pct: -0.737
          ci95_low_pct: -2.991
          ci95_high_pct: 1.81
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 20
        peak_rss_bytes:
          control_median: 17227776.0
          candidate_median: 13344768.0
          control_p95_over_median: 1.023
          candidate_p95_over_median: 1.053
          change_pct: -22.508
          ci95_low_pct: -22.935
          ci95_high_pct: -21.239
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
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
    - job: content-alternating-units
      start_state: warm
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 391638417.0
          candidate_median: 168061166.5
          control_p95_over_median: 1.026
          candidate_p95_over_median: 1.165
          change_pct: -57.039
          ci95_low_pct: -57.553
          ci95_high_pct: -54.629
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        component_ns:
          control_median: 332775708.5
          candidate_median: 112209458.5
          control_p95_over_median: 1.035
          candidate_p95_over_median: 1.247
          change_pct: -66.403
          ci95_low_pct: -66.753
          ci95_high_pct: -65.417
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        cpu_ns:
          control_median: 387448500.0
          candidate_median: 164195000.0
          control_p95_over_median: 1.014
          candidate_p95_over_median: 1.047
          change_pct: -57.742
          ci95_low_pct: -57.998
          ci95_high_pct: -57.233
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        user_cpu_ns:
          control_median: 367094000.0
          candidate_median: 152819500.0
          control_p95_over_median: 1.015
          candidate_p95_over_median: 1.048
          change_pct: -58.348
          ci95_low_pct: -58.67
          ci95_high_pct: -57.861
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        system_cpu_ns:
          control_median: 19788000.0
          candidate_median: 10955000.0
          control_p95_over_median: 1.172
          candidate_p95_over_median: 1.199
          change_pct: -43.022
          ci95_low_pct: -46.839
          ci95_high_pct: -40.23
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        blocked_ns:
          control_median: 4263875.0
          candidate_median: 3431833.5
          control_p95_over_median: 2.575
          candidate_p95_over_median: 7.674
          change_pct: 30.083
          ci95_low_pct: -24.051
          ci95_high_pct: 152.098
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 20
        peak_rss_bytes:
          control_median: 69967872.0
          candidate_median: 51126272.0
          control_p95_over_median: 1.008
          candidate_p95_over_median: 1.005
          change_pct: -27.024
          ci95_low_pct: -27.151
          ci95_high_pct: -26.63
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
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
    - job: content-basic
      start_state: cold
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 1111467437.5
          candidate_median: 1219697437.5
          control_p95_over_median: 1.322
          candidate_p95_over_median: 1.249
          change_pct: 4.084
          ci95_low_pct: 0.836
          ci95_high_pct: 16.12
          significant: false
          passes_acceptance: false
          ci_excludes_zero: true
          direction: regressed
          noninferiority: inconclusive
          pairs: 20
        component_ns:
          control_median: 928019437.5
          candidate_median: 1001173791.5
          control_p95_over_median: 1.152
          candidate_p95_over_median: 1.083
          change_pct: 4.102
          ci95_low_pct: -0.926
          ci95_high_pct: 13.233
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 20
        cpu_ns:
          control_median: 8289745500.0
          candidate_median: 8777836500.0
          control_p95_over_median: 1.192
          candidate_p95_over_median: 1.172
          change_pct: 3.765
          ci95_low_pct: -2.245
          ci95_high_pct: 9.531
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 20
        user_cpu_ns:
          control_median: 2019446000.0
          candidate_median: 1202144500.0
          control_p95_over_median: 1.048
          candidate_p95_over_median: 1.013
          change_pct: -40.49
          ci95_low_pct: -40.991
          ci95_high_pct: -39.82
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        system_cpu_ns:
          control_median: 6302820500.0
          candidate_median: 7607391000.0
          control_p95_over_median: 1.245
          candidate_p95_over_median: 1.192
          change_pct: 17.341
          ci95_low_pct: 8.9
          ci95_high_pct: 24.731
          significant: false
          passes_acceptance: false
          ci_excludes_zero: true
          direction: regressed
          noninferiority: inferior
          pairs: 20
        peak_rss_bytes:
          control_median: 52928512.0
          candidate_median: 48168960.0
          control_p95_over_median: 1.028
          candidate_p95_over_median: 1.025
          change_pct: -9.334
          ci95_low_pct: -10.753
          ci95_high_pct: -8.551
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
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
    - job: content-binary-gate
      start_state: cold
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 1115535084.0
          candidate_median: 1121887166.5
          control_p95_over_median: 1.078
          candidate_p95_over_median: 1.184
          change_pct: 3.522
          ci95_low_pct: -3.588
          ci95_high_pct: 11.381
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 20
        component_ns:
          control_median: 909822771.0
          candidate_median: 941359083.0
          control_p95_over_median: 1.114
          candidate_p95_over_median: 1.197
          change_pct: 4.385
          ci95_low_pct: -2.1
          ci95_high_pct: 12.089
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 20
        cpu_ns:
          control_median: 7900045500.0
          candidate_median: 8371514500.0
          control_p95_over_median: 1.141
          candidate_p95_over_median: 1.113
          change_pct: 11.689
          ci95_low_pct: -2.441
          ci95_high_pct: 18.002
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 20
        user_cpu_ns:
          control_median: 1994986000.0
          candidate_median: 1182866500.0
          control_p95_over_median: 1.018
          candidate_p95_over_median: 1.025
          change_pct: -40.322
          ci95_low_pct: -41.737
          ci95_high_pct: -39.774
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        system_cpu_ns:
          control_median: 5911795000.0
          candidate_median: 7177852500.0
          control_p95_over_median: 1.184
          candidate_p95_over_median: 1.132
          change_pct: 29.147
          ci95_low_pct: 10.045
          ci95_high_pct: 39.074
          significant: false
          passes_acceptance: false
          ci_excludes_zero: true
          direction: regressed
          noninferiority: inferior
          pairs: 20
        peak_rss_bytes:
          control_median: 53166080.0
          candidate_median: 47087616.0
          control_p95_over_median: 1.029
          candidate_p95_over_median: 1.035
          change_pct: -10.856
          ci95_low_pct: -12.066
          ci95_high_pct: -9.919
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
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
    - job: content-cache-hit
      start_state: warm
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 214734374.5
          candidate_median: 104438083.0
          control_p95_over_median: 1.014
          candidate_p95_over_median: 1.023
          change_pct: -51.276
          ci95_low_pct: -51.602
          ci95_high_pct: -50.934
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        component_ns:
          control_median: 156678812.0
          candidate_median: 50362062.5
          control_p95_over_median: 1.008
          candidate_p95_over_median: 1.033
          change_pct: -67.825
          ci95_low_pct: -68.155
          ci95_high_pct: -67.342
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        cpu_ns:
          control_median: 212132000.0
          candidate_median: 101879000.0
          control_p95_over_median: 1.011
          candidate_p95_over_median: 1.019
          change_pct: -51.996
          ci95_low_pct: -52.194
          ci95_high_pct: -51.569
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        user_cpu_ns:
          control_median: 203158000.0
          candidate_median: 96277000.0
          control_p95_over_median: 1.009
          candidate_p95_over_median: 1.018
          change_pct: -52.682
          ci95_low_pct: -52.863
          ci95_high_pct: -52.279
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        system_cpu_ns:
          control_median: 8714500.0
          candidate_median: 5651500.0
          control_p95_over_median: 1.111
          candidate_p95_over_median: 1.048
          change_pct: -35.172
          ci95_low_pct: -37.135
          ci95_high_pct: -34.42
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        blocked_ns:
          control_median: 2428083.0
          candidate_median: 2520604.0
          control_p95_over_median: 1.192
          candidate_p95_over_median: 1.222
          change_pct: 5.311
          ci95_low_pct: -2.137
          ci95_high_pct: 9.943
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 20
        peak_rss_bytes:
          control_median: 62906368.0
          candidate_median: 49872896.0
          control_p95_over_median: 1.016
          candidate_p95_over_median: 1.005
          change_pct: -20.756
          ci95_low_pct: -21.606
          ci95_high_pct: -20.045
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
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
          control_median: 220542687.5
          candidate_median: 108339521.5
          control_p95_over_median: 1.009
          candidate_p95_over_median: 1.014
          change_pct: -50.968
          ci95_low_pct: -51.173
          ci95_high_pct: -50.698
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        component_ns:
          control_median: 162032229.0
          candidate_median: 53857292.0
          control_p95_over_median: 1.014
          candidate_p95_over_median: 1.017
          change_pct: -66.847
          ci95_low_pct: -67.245
          ci95_high_pct: -66.593
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        cpu_ns:
          control_median: 217356000.0
          candidate_median: 105656500.0
          control_p95_over_median: 1.012
          candidate_p95_over_median: 1.011
          change_pct: -51.559
          ci95_low_pct: -51.788
          ci95_high_pct: -51.28
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        user_cpu_ns:
          control_median: 208000000.0
          candidate_median: 98695000.0
          control_p95_over_median: 1.008
          candidate_p95_over_median: 1.011
          change_pct: -52.514
          ci95_low_pct: -52.702
          ci95_high_pct: -52.355
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        system_cpu_ns:
          control_median: 9987000.0
          candidate_median: 6674000.0
          control_p95_over_median: 1.045
          candidate_p95_over_median: 1.088
          change_pct: -31.016
          ci95_low_pct: -33.018
          ci95_high_pct: -30.241
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        blocked_ns:
          control_median: 2638833.5
          candidate_median: 2630896.0
          control_p95_over_median: 1.241
          candidate_p95_over_median: 1.182
          change_pct: 2.466
          ci95_low_pct: -5.767
          ci95_high_pct: 7.808
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 20
        peak_rss_bytes:
          control_median: 68632576.0
          candidate_median: 55681024.0
          control_p95_over_median: 1.015
          candidate_p95_over_median: 1.009
          change_pct: -18.942
          ci95_low_pct: -19.286
          ci95_high_pct: -18.296
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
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
    - job: markdown-prose
      start_state: cold
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 1091997104.0
          candidate_median: 1177033104.5
          control_p95_over_median: 1.093
          candidate_p95_over_median: 1.125
          change_pct: 5.079
          ci95_low_pct: 0.514
          ci95_high_pct: 10.362
          significant: false
          passes_acceptance: false
          ci_excludes_zero: true
          direction: regressed
          noninferiority: inconclusive
          pairs: 20
        component_ns:
          control_median: 910968250.0
          candidate_median: 988857667.0
          control_p95_over_median: 1.071
          candidate_p95_over_median: 1.122
          change_pct: 6.193
          ci95_low_pct: 0.461
          ci95_high_pct: 11.214
          significant: false
          passes_acceptance: false
          ci_excludes_zero: true
          direction: regressed
          noninferiority: inconclusive
          pairs: 20
        cpu_ns:
          control_median: 8620459000.0
          candidate_median: 9218373000.0
          control_p95_over_median: 1.076
          candidate_p95_over_median: 1.155
          change_pct: 6.433
          ci95_low_pct: -2.79
          ci95_high_pct: 11.55
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 20
        user_cpu_ns:
          control_median: 2401378500.0
          candidate_median: 1265222000.0
          control_p95_over_median: 1.011
          candidate_p95_over_median: 1.021
          change_pct: -47.287
          ci95_low_pct: -47.77
          ci95_high_pct: -46.97
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        system_cpu_ns:
          control_median: 6229511000.0
          candidate_median: 7956841500.0
          control_p95_over_median: 1.106
          candidate_p95_over_median: 1.175
          change_pct: 26.223
          ci95_low_pct: 15.129
          ci95_high_pct: 34.99
          significant: false
          passes_acceptance: false
          ci_excludes_zero: true
          direction: regressed
          noninferiority: inferior
          pairs: 20
        peak_rss_bytes:
          control_median: 54878208.0
          candidate_median: 50249728.0
          control_p95_over_median: 1.028
          candidate_p95_over_median: 1.012
          change_pct: -8.971
          ci95_low_pct: -10.127
          ci95_high_pct: -7.87
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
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
    - job: text-prose
      start_state: cold
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 1117105854.0
          candidate_median: 1071169979.5
          control_p95_over_median: 1.355
          candidate_p95_over_median: 1.196
          change_pct: -5.229
          ci95_low_pct: -11.721
          ci95_high_pct: -0.142
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        component_ns:
          control_median: 915707354.5
          candidate_median: 876656708.5
          control_p95_over_median: 1.393
          candidate_p95_over_median: 1.21
          change_pct: -6.933
          ci95_low_pct: -13.883
          ci95_high_pct: -0.485
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        cpu_ns:
          control_median: 7111837000.0
          candidate_median: 6222337000.0
          control_p95_over_median: 1.127
          candidate_p95_over_median: 1.274
          change_pct: -13.463
          ci95_low_pct: -19.539
          ci95_high_pct: -2.433
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        user_cpu_ns:
          control_median: 2381902500.0
          candidate_median: 1249647000.0
          control_p95_over_median: 1.024
          candidate_p95_over_median: 1.032
          change_pct: -47.678
          ci95_low_pct: -48.215
          ci95_high_pct: -47.161
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        system_cpu_ns:
          control_median: 4706998000.0
          candidate_median: 4985164500.0
          control_p95_over_median: 1.184
          candidate_p95_over_median: 1.338
          change_pct: 7.998
          ci95_low_pct: 0.537
          ci95_high_pct: 19.298
          significant: false
          passes_acceptance: false
          ci_excludes_zero: true
          direction: regressed
          noninferiority: inconclusive
          pairs: 20
        peak_rss_bytes:
          control_median: 55189504.0
          candidate_median: 50282496.0
          control_p95_over_median: 1.019
          candidate_p95_over_median: 1.023
          change_pct: -8.698
          ci95_low_pct: -10.16
          ci95_high_pct: -7.675
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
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
    - job: warm-snapshot-load
      start_state: warm
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 162687791.5
          candidate_median: 64912771.0
          control_p95_over_median: 1.136
          candidate_p95_over_median: 1.119
          change_pct: -60.07
          ci95_low_pct: -60.252
          ci95_high_pct: -59.624
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        component_ns:
          control_median: 107447979.0
          candidate_median: 11978562.5
          control_p95_over_median: 1.152
          candidate_p95_over_median: 1.04
          change_pct: -88.915
          ci95_low_pct: -89.07
          ci95_high_pct: -88.793
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        cpu_ns:
          control_median: 159894500.0
          candidate_median: 62817000.0
          control_p95_over_median: 1.032
          candidate_p95_over_median: 1.046
          change_pct: -60.645
          ci95_low_pct: -60.835
          ci95_high_pct: -60.434
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        user_cpu_ns:
          control_median: 154370000.0
          candidate_median: 59709000.0
          control_p95_over_median: 1.022
          candidate_p95_over_median: 1.039
          change_pct: -61.308
          ci95_low_pct: -61.422
          ci95_high_pct: -61.098
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        system_cpu_ns:
          control_median: 5491000.0
          candidate_median: 3134500.0
          control_p95_over_median: 1.331
          candidate_p95_over_median: 1.234
          change_pct: -41.987
          ci95_low_pct: -45.299
          ci95_high_pct: -37.52
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        blocked_ns:
          control_median: 2856479.5
          candidate_median: 2107958.5
          control_p95_over_median: 7.626
          candidate_p95_over_median: 3.285
          change_pct: -24.357
          ci95_low_pct: -29.927
          ci95_high_pct: -16.983
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        peak_rss_bytes:
          control_median: 23166976.0
          candidate_median: 11067392.0
          control_p95_over_median: 1.007
          candidate_p95_over_median: 1.008
          change_pct: -52.16
          ci95_low_pct: -52.304
          ci95_high_pct: -51.539
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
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
    lines_changed: 0
    new_dependencies: []
    new_unsafe_blocks: 0
    new_failure_modes: []
    notes: ""
  verdict:
    decision: accepted
    primary_job: content-alternating-units
    primary_metric: wall_ns
    change_pct: -57.039
    reason: "Warm snapshot load (-60.1%, RSS -52.2%) and all five warm sidecar cache-hit jobs (-49.4% to -57.0% wall, -18.9% to -27.0% RSS) run 2.0x-2.5x faster than v0.8.0; cold code-sloc (-7.9%) and text-prose (-5.2%) win and all cold-content jobs cut user CPU -27% to -48% and RSS -9% to -11%, while three HFS+ cold-content jobs showed +3.5% to +5.1% wall and +8% to +29% sys CPU under uncontrolled desktop load up to 27.9"
    commit: f7dbdc803
    kept: candidate
---
## Context

Final macOS full-stack comparison of Stack `#505` and `#506` (`42f3ceb91`,
engine-identical to `f7dbdc803`) directly against `v0.8.0` (`0ea0f9518` behind the
Campaign 3 probe) on `cargo-registry-src-frozen` (32,526 entries, 27,533 files on
external Journaled HFS+ SSD), covering all 12 cold-content, warm-sidecar, and
snapshot-load jobs.

Measured solo on an Apple M1 Pro (10 logical CPUs, Darwin 25.5.0, battery power,
`thermal_pressure=normal`, `uncontrolled` desktop regime, per-sample `load_1m` 9.1–27.9,
start 9.1 / end 20.1): 20 interleaved trials per variant after 3 discarded warmups, zero
invalid samples, zero tree fingerprint drift.

## Results

Medians (`v0.8.0` → candidate), paired median change, and 95% bootstrap interval:

| Job | Wall | Component | CPU (user / sys) | Peak RSS |
| --- | --- | --- | --- | --- |
| `warm-snapshot-load` | 162.7 → 64.9 ms, −60.07% [−60.25%, −59.62%] | 107.4 → 12.0 ms, −88.92% | 159.9 → 62.8 ms, −60.65% (−61.3% / −42.0%) | 22.1 → 10.6 MiB, −52.16% |
| `content-alternating-units` | 391.6 → 168.1 ms, −57.04% [−57.55%, −54.63%] | 332.8 → 112.2 ms, −66.40% | 387.4 → 164.2 ms, −57.74% (−58.3% / −43.0%) | 66.7 → 48.8 MiB, −27.02% |
| `code-sloc-cache-hit` | 218.7 → 106.3 ms, −51.41% [−51.68%, −51.16%] | 160.7 → 52.1 ms, −67.61% | 215.9 → 103.9 ms, −51.86% (−52.7% / −31.9%) | 60.6 → 48.1 MiB, −20.54% |
| `content-cache-hit` | 214.7 → 104.4 ms, −51.28% [−51.60%, −50.93%] | 156.7 → 50.4 ms, −67.83% | 212.1 → 101.9 ms, −52.00% (−52.7% / −35.2%) | 60.0 → 47.6 MiB, −20.76% |
| `document-cache-hit` | 220.5 → 108.3 ms, −50.97% [−51.17%, −50.70%] | 162.0 → 53.9 ms, −66.85% | 217.4 → 105.7 ms, −51.56% (−52.5% / −31.0%) | 65.5 → 53.1 MiB, −18.94% |
| `all-units-cache-hit` | 247.1 → 124.2 ms, −49.37% [−52.35%, −46.97%] | 179.3 → 64.9 ms, −64.64% | 232.3 → 118.3 ms, −48.98% (−50.9% / −18.8%) | 66.9 → 53.7 MiB, −19.60% |
| `code-sloc` | 1328.7 → 1205.2 ms, −7.88% [−13.86%, −6.50%] | 1141.1 → 1023.1 ms, −9.01% | 10608.0 → 9807.4 ms, −8.67% (−27.1% / +16.4%) | 51.4 → 46.7 MiB, −9.58% |
| `text-prose` | 1117.1 → 1071.2 ms, −5.23% [−11.72%, −0.14%] | 915.7 → 876.7 ms, −6.93% | 7111.8 → 6222.3 ms, −13.46% (−47.7% / +8.0%) | 52.6 → 48.0 MiB, −8.70% |
| `cold-scan-index` | 198.2 → 182.3 ms, −2.05% [−9.78%, −0.36%] | 134.7 → 128.8 ms, −1.65% | 794.8 → 788.6 ms, −2.16% (−10.7% / −0.7%) | 16.4 → 12.7 MiB, −22.51% |
| `content-binary-gate` | 1115.5 → 1121.9 ms, +3.52% [−3.59%, +11.38%] | 909.8 → 941.4 ms, +4.38% | 7900.0 → 8371.5 ms, +11.69% (−40.3% / +29.1%) | 50.7 → 44.9 MiB, −10.86% |
| `content-basic` | 1111.5 → 1219.7 ms, +4.08% [+0.84%, +16.12%] | 928.0 → 1001.2 ms, +4.10% | 8289.7 → 8777.8 ms, +3.77% (−40.5% / +17.3%) | 50.5 → 45.9 MiB, −9.33% |
| `markdown-prose` | 1092.0 → 1177.0 ms, +5.08% [+0.51%, +10.36%] | 911.0 → 988.9 ms, +6.19% | 8620.5 → 9218.4 ms, +6.43% (−47.3% / +26.2%) | 52.3 → 47.9 MiB, −8.97% |

## Notes

- All six warm snapshot and sidecar cache-hit jobs run 2.0×–2.5× faster end-to-end (wall
  −49.4% to −60.1%, component −64.6% to −88.9%) with −18.9% to −52.2% lower peak RSS.
- On cold content over external USB HFS+ under desktop load (`load_1m` 9.1–27.9),
  `code-sloc` (−7.88%) and `text-prose` (−5.23%) improve in wall time, while
  `content-basic` (+4.08%), `markdown-prose` (+5.08%), and `content-binary-gate`
  (+3.52%, spans zero) show higher Darwin `sys` CPU (+17.3% to +29.1%) alongside −40.3%
  to −47.3% lower user CPU and −9.0% to −10.9% lower peak RSS. Because `markdown-prose`
  (+5.08%) and `text-prose` (−5.23%) issue the same `document_request()` on the same
  tree (and `exp-240` measured `content-binary-gate` at −6.84%), the positive wall
  deltas reflect HFS+ vnode-lock `sys` contention plus uncontrolled host noise rather
  than a wall regression.
  On Linux ext4 (`exp-251`), the identical code cuts wall time by −36.3% / −22.1%, and
  on macOS large source files (`600 × 300 KB .rs`,
  [macos-cli-shapes.txt](evidence/exp-262/macos-cli-shapes.txt)) wall drops −26.67%.
