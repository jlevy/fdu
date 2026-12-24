---
title: "macOS: Tier 1 and Linux fixes against v0.8.0 on rustup-toolchains (APFS)"
softschema:
  contract: fdu.performance:Experiment/v1
  schema: experiment.schema.yaml
  envelope: experiment
  status: enforced
experiment:
  id: exp-258
  title: "macOS: Tier 1 and Linux fixes against v0.8.0 on rustup-toolchains (APFS)"
  date: "2026-12-24"
  hypotheses:
    - H203
    - H204
    - H205
    - H212
    - H213
    - H216
    - H217
    - H218
    - H219
    - H220
    - H221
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
    run_artifact: docs/project/experiments/evidence/exp-258/run.json.gz
  results:
    - job: aggregate-summary
      start_state: cold
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 256437979.0
          candidate_median: 261980687.5
          control_p95_over_median: 1.146
          candidate_p95_over_median: 1.26
          change_pct: 1.769
          ci95_low_pct: 0.226
          ci95_high_pct: 3.843
          significant: false
          passes_acceptance: false
          ci_excludes_zero: true
          direction: regressed
          noninferiority: inconclusive
          pairs: 20
        component_ns:
          control_median: 251562250.5
          candidate_median: 256832562.5
          control_p95_over_median: 1.149
          candidate_p95_over_median: 1.264
          change_pct: 1.829
          ci95_low_pct: 0.359
          ci95_high_pct: 3.862
          significant: false
          passes_acceptance: false
          ci_excludes_zero: true
          direction: regressed
          noninferiority: inconclusive
          pairs: 20
        cpu_ns:
          control_median: 1174831500.0
          candidate_median: 1208636500.0
          control_p95_over_median: 1.122
          candidate_p95_over_median: 1.269
          change_pct: 3.037
          ci95_low_pct: -3.438
          ci95_high_pct: 6.177
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 20
        user_cpu_ns:
          control_median: 30614500.0
          candidate_median: 26150500.0
          control_p95_over_median: 1.07
          candidate_p95_over_median: 1.1
          change_pct: -14.702
          ci95_low_pct: -15.505
          ci95_high_pct: -13.761
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        system_cpu_ns:
          control_median: 1143140000.0
          candidate_median: 1182935500.0
          control_p95_over_median: 1.125
          candidate_p95_over_median: 1.272
          change_pct: 3.471
          ci95_low_pct: -3.157
          ci95_high_pct: 6.727
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 20
        peak_rss_bytes:
          control_median: 11329536.0
          candidate_median: 12189696.0
          control_p95_over_median: 1.114
          candidate_p95_over_median: 1.358
          change_pct: 6.548
          ci95_low_pct: 1.895
          ci95_high_pct: 14.802
          significant: false
          passes_acceptance: false
          ci_excludes_zero: true
          direction: regressed
          noninferiority: inconclusive
          pairs: 20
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
    - job: cold-scan-index
      start_state: cold
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 403476937.5
          candidate_median: 401759125.0
          control_p95_over_median: 1.115
          candidate_p95_over_median: 1.03
          change_pct: -0.422
          ci95_low_pct: -2.254
          ci95_high_pct: 0.464
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 20
        component_ns:
          control_median: 253729208.5
          candidate_median: 254123917.0
          control_p95_over_median: 1.179
          candidate_p95_over_median: 1.044
          change_pct: -0.312
          ci95_low_pct: -2.943
          ci95_high_pct: 2.47
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 20
        cpu_ns:
          control_median: 1333491000.0
          candidate_median: 1336009000.0
          control_p95_over_median: 1.39
          candidate_p95_over_median: 1.057
          change_pct: -0.31
          ci95_low_pct: -3.782
          ci95_high_pct: 1.618
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 20
        user_cpu_ns:
          control_median: 194992500.0
          candidate_median: 177763500.0
          control_p95_over_median: 1.037
          candidate_p95_over_median: 1.023
          change_pct: -8.872
          ci95_low_pct: -9.401
          ci95_high_pct: -8.126
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        system_cpu_ns:
          control_median: 1139541500.0
          candidate_median: 1158791000.0
          control_p95_over_median: 1.448
          candidate_p95_over_median: 1.065
          change_pct: 0.973
          ci95_low_pct: -3.005
          ci95_high_pct: 3.242
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 20
        peak_rss_bytes:
          control_median: 28311552.0
          candidate_median: 22937600.0
          control_p95_over_median: 1.102
          candidate_p95_over_median: 1.047
          change_pct: -19.207
          ci95_low_pct: -22.075
          ci95_high_pct: -16.827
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
    - job: cold-snapshot-save
      start_state: cold
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 460037062.5
          candidate_median: 451668062.5
          control_p95_over_median: 5.386
          candidate_p95_over_median: 5.485
          change_pct: -1.595
          ci95_low_pct: -5.095
          ci95_high_pct: 2.713
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 20
        component_ns:
          control_median: 29855125.5
          candidate_median: 24350895.5
          control_p95_over_median: 68.658
          candidate_p95_over_median: 85.04
          change_pct: -14.033
          ci95_low_pct: -24.724
          ci95_high_pct: -2.893
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        cpu_ns:
          control_median: 1385107000.0
          candidate_median: 1374015500.0
          control_p95_over_median: 1.06
          candidate_p95_over_median: 1.095
          change_pct: -2.675
          ci95_low_pct: -5.585
          ci95_high_pct: 2.132
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 20
        user_cpu_ns:
          control_median: 209129000.0
          candidate_median: 186091500.0
          control_p95_over_median: 1.019
          candidate_p95_over_median: 1.017
          change_pct: -10.974
          ci95_low_pct: -11.769
          ci95_high_pct: -9.841
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        system_cpu_ns:
          control_median: 1176358000.0
          candidate_median: 1184153000.0
          control_p95_over_median: 1.068
          candidate_p95_over_median: 1.113
          change_pct: -0.963
          ci95_low_pct: -4.832
          ci95_high_pct: 4.248
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 20
        peak_rss_bytes:
          control_median: 37347328.0
          candidate_median: 29122560.0
          control_p95_over_median: 1.049
          candidate_p95_over_median: 1.085
          change_pct: -21.241
          ci95_low_pct: -24.335
          ci95_high_pct: -19.156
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
    - job: default-tree
      start_state: warm
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 277687396.0
          candidate_median: 285469917.0
          control_p95_over_median: 1.187
          candidate_p95_over_median: 1.223
          change_pct: 1.657
          ci95_low_pct: -3.911
          ci95_high_pct: 5.132
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 20
        component_ns:
          control_median: 272570916.5
          candidate_median: 280476916.5
          control_p95_over_median: 1.17
          candidate_p95_over_median: 1.221
          change_pct: 1.917
          ci95_low_pct: -3.764
          ci95_high_pct: 5.046
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 20
        cpu_ns:
          control_median: 1193671500.0
          candidate_median: 1191987500.0
          control_p95_over_median: 1.13
          candidate_p95_over_median: 1.094
          change_pct: 0.397
          ci95_low_pct: -6.334
          ci95_high_pct: 4.042
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 20
        user_cpu_ns:
          control_median: 43286500.0
          candidate_median: 37996000.0
          control_p95_over_median: 1.058
          candidate_p95_over_median: 1.032
          change_pct: -12.501
          ci95_low_pct: -14.493
          ci95_high_pct: -10.262
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        system_cpu_ns:
          control_median: 1151294000.0
          candidate_median: 1153847000.0
          control_p95_over_median: 1.132
          candidate_p95_over_median: 1.096
          change_pct: 0.887
          ci95_low_pct: -6.069
          ci95_high_pct: 4.734
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 20
        peak_rss_bytes:
          control_median: 13533184.0
          candidate_median: 13516800.0
          control_p95_over_median: 1.168
          candidate_p95_over_median: 1.114
          change_pct: -2.573
          ci95_low_pct: -5.376
          ci95_high_pct: 1.624
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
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
    - job: opened-discovery
      start_state: cold
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 1303146333.5
          candidate_median: 1235364208.0
          control_p95_over_median: 1.039
          candidate_p95_over_median: 1.036
          change_pct: -5.547
          ci95_low_pct: -6.802
          ci95_high_pct: -2.829
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        component_ns:
          control_median: 869404062.5
          candidate_median: 806634875.0
          control_p95_over_median: 1.051
          candidate_p95_over_median: 1.051
          change_pct: -7.541
          ci95_low_pct: -8.951
          ci95_high_pct: -4.407
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        cpu_ns:
          control_median: 1360157500.0
          candidate_median: 1286058000.0
          control_p95_over_median: 1.024
          candidate_p95_over_median: 1.028
          change_pct: -5.277
          ci95_low_pct: -6.233
          ci95_high_pct: -3.634
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        user_cpu_ns:
          control_median: 1015404000.0
          candidate_median: 951257500.0
          control_p95_over_median: 1.013
          candidate_p95_over_median: 1.011
          change_pct: -6.353
          ci95_low_pct: -6.824
          ci95_high_pct: -5.789
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        system_cpu_ns:
          control_median: 345329000.0
          candidate_median: 333712500.0
          control_p95_over_median: 1.057
          candidate_p95_over_median: 1.088
          change_pct: -3.006
          ci95_low_pct: -5.757
          ci95_high_pct: 0.977
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 20
        peak_rss_bytes:
          control_median: 113565696.0
          candidate_median: 87261184.0
          control_p95_over_median: 1.008
          candidate_p95_over_median: 1.013
          change_pct: -23.203
          ci95_low_pct: -23.552
          ci95_high_pct: -22.826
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
    - job: render-json
      start_state: cold
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 855000125.5
          candidate_median: 793840916.5
          control_p95_over_median: 1.139
          candidate_p95_over_median: 1.113
          change_pct: -9.326
          ci95_low_pct: -11.581
          ci95_high_pct: -4.018
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        component_ns:
          control_median: 153150792.0
          candidate_median: 172843937.5
          control_p95_over_median: 1.119
          candidate_p95_over_median: 1.088
          change_pct: 12.436
          ci95_low_pct: 11.471
          ci95_high_pct: 13.72
          significant: false
          passes_acceptance: false
          ci_excludes_zero: true
          direction: regressed
          noninferiority: inferior
          pairs: 20
        cpu_ns:
          control_median: 1796950500.0
          candidate_median: 1732400000.0
          control_p95_over_median: 1.047
          candidate_p95_over_median: 1.134
          change_pct: -2.211
          ci95_low_pct: -5.874
          ci95_high_pct: -1.044
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: noninferior
          pairs: 20
        user_cpu_ns:
          control_median: 610259000.0
          candidate_median: 534402000.0
          control_p95_over_median: 1.025
          candidate_p95_over_median: 1.007
          change_pct: -12.595
          ci95_low_pct: -12.951
          ci95_high_pct: -12.053
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        system_cpu_ns:
          control_median: 1188130500.0
          candidate_median: 1201073000.0
          control_p95_over_median: 1.069
          candidate_p95_over_median: 1.19
          change_pct: 3.053
          ci95_low_pct: -2.835
          ci95_high_pct: 5.674
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 20
        peak_rss_bytes:
          control_median: 138362880.0
          candidate_median: 131792896.0
          control_p95_over_median: 1.012
          candidate_p95_over_median: 1.015
          change_pct: -4.965
          ci95_low_pct: -5.461
          ci95_high_pct: -3.996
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
    - job: render-long
      start_state: cold
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 940191542.0
          candidate_median: 657271396.0
          control_p95_over_median: 1.234
          candidate_p95_over_median: 1.299
          change_pct: -30.455
          ci95_low_pct: -31.949
          ci95_high_pct: -28.04
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        component_ns:
          control_median: 219107395.5
          candidate_median: 16374999.5
          control_p95_over_median: 1.177
          candidate_p95_over_median: 1.262
          change_pct: -92.643
          ci95_low_pct: -92.765
          ci95_high_pct: -92.307
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        cpu_ns:
          control_median: 1844432000.0
          candidate_median: 1558816500.0
          control_p95_over_median: 1.065
          candidate_p95_over_median: 1.071
          change_pct: -14.048
          ci95_low_pct: -20.321
          ci95_high_pct: -12.056
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        user_cpu_ns:
          control_median: 675593000.0
          candidate_median: 380670500.0
          control_p95_over_median: 1.025
          candidate_p95_over_median: 1.046
          change_pct: -43.53
          ci95_low_pct: -44.058
          ci95_high_pct: -42.951
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        system_cpu_ns:
          control_median: 1170568500.0
          candidate_median: 1177583500.0
          control_p95_over_median: 1.1
          candidate_p95_over_median: 1.088
          change_pct: 1.812
          ci95_low_pct: -7.443
          ci95_high_pct: 6.335
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 20
        peak_rss_bytes:
          control_median: 138108928.0
          candidate_median: 129966080.0
          control_p95_over_median: 1.019
          candidate_p95_over_median: 1.01
          change_pct: -6.015
          ci95_low_pct: -6.697
          ci95_high_pct: -5.12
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
    - job: render-paths
      start_state: cold
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 793322020.5
          candidate_median: 510935541.5
          control_p95_over_median: 1.494
          candidate_p95_over_median: 1.309
          change_pct: -36.041
          ci95_low_pct: -39.081
          ci95_high_pct: -33.754
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        component_ns:
          control_median: 199641062.5
          candidate_median: 12037896.0
          control_p95_over_median: 1.241
          candidate_p95_over_median: 1.38
          change_pct: -94.032
          ci95_low_pct: -94.112
          ci95_high_pct: -93.868
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        cpu_ns:
          control_median: 1320825000.0
          candidate_median: 1049625000.0
          control_p95_over_median: 1.083
          candidate_p95_over_median: 1.092
          change_pct: -20.573
          ci95_low_pct: -21.974
          ci95_high_pct: -19.425
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        user_cpu_ns:
          control_median: 652188000.0
          candidate_median: 372896000.0
          control_p95_over_median: 1.049
          candidate_p95_over_median: 1.018
          change_pct: -42.99
          ci95_low_pct: -43.195
          ci95_high_pct: -42.766
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        system_cpu_ns:
          control_median: 674064000.0
          candidate_median: 677136500.0
          control_p95_over_median: 1.144
          candidate_p95_over_median: 1.146
          change_pct: 0.848
          ci95_low_pct: -1.41
          ci95_high_pct: 4.662
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 20
        peak_rss_bytes:
          control_median: 138084352.0
          candidate_median: 130736128.0
          control_p95_over_median: 1.017
          candidate_p95_over_median: 1.018
          change_pct: -5.555
          ci95_low_pct: -6.278
          ci95_high_pct: -5.158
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
    - job: render-yaml
      start_state: cold
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 900432875.0
          candidate_median: 803291187.0
          control_p95_over_median: 1.141
          candidate_p95_over_median: 1.306
          change_pct: -9.471
          ci95_low_pct: -12.421
          ci95_high_pct: -6.522
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        component_ns:
          control_median: 171985770.5
          candidate_median: 152204896.0
          control_p95_over_median: 1.267
          candidate_p95_over_median: 1.385
          change_pct: -10.902
          ci95_low_pct: -15.657
          ci95_high_pct: -9.538
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        cpu_ns:
          control_median: 1817386000.0
          candidate_median: 1677546500.0
          control_p95_over_median: 1.042
          candidate_p95_over_median: 1.107
          change_pct: -6.282
          ci95_low_pct: -11.507
          ci95_high_pct: -5.228
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        user_cpu_ns:
          control_median: 631622500.0
          candidate_median: 515326000.0
          control_p95_over_median: 1.022
          candidate_p95_over_median: 1.036
          change_pct: -18.092
          ci95_low_pct: -18.46
          ci95_high_pct: -17.766
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        system_cpu_ns:
          control_median: 1181664000.0
          candidate_median: 1160960000.0
          control_p95_over_median: 1.059
          candidate_p95_over_median: 1.119
          change_pct: -0.286
          ci95_low_pct: -8.222
          ci95_high_pct: 2.124
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 20
        peak_rss_bytes:
          control_median: 138846208.0
          candidate_median: 130916352.0
          control_p95_over_median: 1.017
          candidate_p95_over_median: 1.016
          change_pct: -5.813
          ci95_low_pct: -6.534
          ci95_high_pct: -4.866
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
    - job: row-measures-type-mix
      start_state: cold
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 385484374.5
          candidate_median: 296698667.0
          control_p95_over_median: 1.063
          candidate_p95_over_median: 1.188
          change_pct: -21.208
          ci95_low_pct: -24.574
          ci95_high_pct: -18.92
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        component_ns:
          control_median: 113168750.0
          candidate_median: 26790333.5
          control_p95_over_median: 1.031
          candidate_p95_over_median: 1.018
          change_pct: -76.321
          ci95_low_pct: -76.627
          ci95_high_pct: -76.157
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        cpu_ns:
          control_median: 912142500.0
          candidate_median: 823505000.0
          control_p95_over_median: 1.186
          candidate_p95_over_median: 1.361
          change_pct: -9.333
          ci95_low_pct: -10.955
          ci95_high_pct: -3.585
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        user_cpu_ns:
          control_median: 302651000.0
          candidate_median: 203523000.0
          control_p95_over_median: 1.027
          candidate_p95_over_median: 1.026
          change_pct: -32.854
          ci95_low_pct: -33.582
          ci95_high_pct: -32.211
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        system_cpu_ns:
          control_median: 606782500.0
          candidate_median: 622412500.0
          control_p95_over_median: 1.289
          candidate_p95_over_median: 1.473
          change_pct: 2.372
          ci95_low_pct: -0.082
          ci95_high_pct: 11.906
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 20
        peak_rss_bytes:
          control_median: 55902208.0
          candidate_median: 25714688.0
          control_p95_over_median: 1.038
          candidate_p95_over_median: 1.135
          change_pct: -54.219
          ci95_low_pct: -54.823
          ci95_high_pct: -53.132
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
    - job: warm-revalidate
      start_state: warm
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 501733813.0
          candidate_median: 477022958.5
          control_p95_over_median: 1.121
          candidate_p95_over_median: 1.267
          change_pct: -6.824
          ci95_low_pct: -15.047
          ci95_high_pct: 0.581
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 20
        component_ns:
          control_median: 285880750.0
          candidate_median: 312005999.5
          control_p95_over_median: 1.151
          candidate_p95_over_median: 1.321
          change_pct: 5.373
          ci95_low_pct: -5.828
          ci95_high_pct: 20.511
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 20
        cpu_ns:
          control_median: 1050689500.0
          candidate_median: 1027503000.0
          control_p95_over_median: 1.108
          candidate_p95_over_median: 1.158
          change_pct: -3.94
          ci95_low_pct: -9.104
          ci95_high_pct: 1.375
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 20
        user_cpu_ns:
          control_median: 266771000.0
          candidate_median: 218565000.0
          control_p95_over_median: 1.034
          candidate_p95_over_median: 1.05
          change_pct: -18.283
          ci95_low_pct: -19.302
          ci95_high_pct: -17.033
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        system_cpu_ns:
          control_median: 783134000.0
          candidate_median: 803093000.0
          control_p95_over_median: 1.146
          candidate_p95_over_median: 1.195
          change_pct: 0.727
          ci95_low_pct: -5.602
          ci95_high_pct: 8.562
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 20
        peak_rss_bytes:
          control_median: 40067072.0
          candidate_median: 25305088.0
          control_p95_over_median: 1.028
          candidate_p95_over_median: 1.047
          change_pct: -36.543
          ci95_low_pct: -38.734
          ci95_high_pct: -35.412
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
    - job: warm-snapshot-load
      start_state: warm
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 216565625.5
          candidate_median: 162618395.5
          control_p95_over_median: 1.124
          candidate_p95_over_median: 1.186
          change_pct: -24.753
          ci95_low_pct: -25.676
          ci95_high_pct: -24.277
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        component_ns:
          control_median: 65549500.0
          candidate_median: 15777104.5
          control_p95_over_median: 1.028
          candidate_p95_over_median: 1.702
          change_pct: -75.968
          ci95_low_pct: -76.223
          ci95_high_pct: -75.7
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        cpu_ns:
          control_median: 213379500.0
          candidate_median: 159381000.0
          control_p95_over_median: 1.02
          candidate_p95_over_median: 1.039
          change_pct: -25.253
          ci95_low_pct: -25.742
          ci95_high_pct: -24.83
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        user_cpu_ns:
          control_median: 204364500.0
          candidate_median: 153982000.0
          control_p95_over_median: 1.022
          candidate_p95_over_median: 1.027
          change_pct: -24.627
          ci95_low_pct: -24.894
          ci95_high_pct: -24.379
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        system_cpu_ns:
          control_median: 8525500.0
          candidate_median: 4897500.0
          control_p95_over_median: 1.181
          candidate_p95_over_median: 1.525
          change_pct: -41.809
          ci95_low_pct: -47.368
          ci95_high_pct: -35.286
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        blocked_ns:
          control_median: 3445396.0
          candidate_median: 2954000.5
          control_p95_over_median: 7.469
          candidate_p95_over_median: 10.365
          change_pct: -12.292
          ci95_low_pct: -26.721
          ci95_high_pct: 18.207
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 20
        peak_rss_bytes:
          control_median: 32374784.0
          candidate_median: 16105472.0
          control_p95_over_median: 1.005
          candidate_p95_over_median: 1.008
          change_pct: -50.266
          ci95_low_pct: -50.44
          ci95_high_pct: -50.025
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
  reference_tools: []
  complexity:
    lines_changed: 0
    new_dependencies: []
    new_unsafe_blocks: 0
    new_failure_modes: []
    notes: ""
  verdict:
    decision: accepted
    primary_job: render-paths
    primary_metric: wall_ns
    change_pct: -36.041
    reason: "Full-stack macOS APFS check keeps every Tier 1 gain against v0.8.0: render-paths -36.0% (comp -94.0%), render-long -30.5%, warm-snapshot-load -24.8% (RSS -50.3%), row-measures-type-mix -21.2% (RSS -54.2%), render-yaml/json -9.5%/-9.3%, opened-discovery -5.6% (RSS -23.2%)"
    commit: f7dbdc803
    kept: candidate
---
## Context

Final macOS full-stack comparison of Stack `#505` and `#506` (`42f3ceb91`,
engine-identical to `#506` head `f7dbdc803`, which changed only a test, comments, and
docs) directly against the `v0.8.0` engine (`0ea0f9518` behind the Campaign 3 probe) on
internal APFS (`rustup-toolchains`, 78,353 entries).

Measured solo on an Apple M1 Pro (10 logical CPUs, Darwin 25.5.0, battery power,
`thermal_pressure=normal`, `uncontrolled` desktop regime with per-sample `load_1m`
13.9–25.4, start 15.4 / end 14.7): 20 interleaved trials per variant after 3 discarded
warmups, zero invalid samples, zero tree fingerprint drift.

## Results

Medians (`v0.8.0` → candidate), paired median change, and 95% bootstrap interval:

| Job | Wall | Component | CPU (user / sys) | Peak RSS |
| --- | --- | --- | --- | --- |
| `render-paths` | 793.3 → 510.9 ms, −36.04% [−39.08%, −33.75%] | 199.6 → 12.0 ms, −94.03% | 1320.8 → 1049.6 ms, −20.57% (−43.0% / +0.8%) | 131.7 → 124.7 MiB, −5.55% |
| `render-long` | 940.2 → 657.3 ms, −30.45% [−31.95%, −28.04%] | 219.1 → 16.4 ms, −92.64% | 1844.4 → 1558.8 ms, −14.05% (−43.5% / +1.8%) | 131.7 → 123.9 MiB, −6.01% |
| `warm-snapshot-load` | 216.6 → 162.6 ms, −24.75% [−25.68%, −24.28%] | 65.5 → 15.8 ms, −75.97% | 213.4 → 159.4 ms, −25.25% (−24.6% / −41.8%) | 30.9 → 15.4 MiB, −50.27% |
| `row-measures-type-mix` | 385.5 → 296.7 ms, −21.21% [−24.57%, −18.92%] | 113.2 → 26.8 ms, −76.32% | 912.1 → 823.5 ms, −9.33% (−32.9% / +2.4%) | 53.3 → 24.5 MiB, −54.22% |
| `render-yaml` | 900.4 → 803.3 ms, −9.47% [−12.42%, −6.52%] | 172.0 → 152.2 ms, −10.90% | 1817.4 → 1677.5 ms, −6.28% (−18.1% / −0.3%) | 132.4 → 124.9 MiB, −5.81% |
| `render-json` | 855.0 → 793.8 ms, −9.33% [−11.58%, −4.02%] | 153.2 → 172.8 ms, +12.44% | 1797.0 → 1732.4 ms, −2.21% (−12.6% / +3.1%) | 132.0 → 125.7 MiB, −4.96% |
| `warm-revalidate` | 501.7 → 477.0 ms, −6.82% [−15.05%, +0.58%] | 285.9 → 312.0 ms, +5.37% | 1050.7 → 1027.5 ms, −3.94% (−18.3% / +0.7%) | 38.2 → 24.1 MiB, −36.54% |
| `opened-discovery` | 1303.1 → 1235.4 ms, −5.55% [−6.80%, −2.83%] | 869.4 → 806.6 ms, −7.54% | 1360.2 → 1286.1 ms, −5.28% (−6.4% / −3.0%) | 108.3 → 83.2 MiB, −23.20% |
| `cold-snapshot-save` | 460.0 → 451.7 ms, −1.59% [−5.09%, +2.71%] | 29.9 → 24.4 ms, −14.03% | 1385.1 → 1374.0 ms, −2.67% (−11.0% / −1.0%) | 35.6 → 27.8 MiB, −21.24% |
| `cold-scan-index` | 403.5 → 401.8 ms, −0.42% [−2.25%, +0.46%] | 253.7 → 254.1 ms, −0.31% | 1333.5 → 1336.0 ms, −0.31% (−8.9% / +1.0%) | 27.0 → 21.9 MiB, −19.21% |
| `default-tree` | 277.7 → 285.5 ms, +1.66% [−3.91%, +5.13%] | 272.6 → 280.5 ms, +1.92% | 1193.7 → 1192.0 ms, +0.40% (−12.5% / +0.9%) | 12.9 → 12.9 MiB, −2.57% |
| `aggregate-summary` | 256.4 → 262.0 ms, +1.77% [+0.23%, +3.84%] | 251.6 → 256.8 ms, +1.83% | 1174.8 → 1208.6 ms, +3.04% (−14.7% / +3.5%) | 10.8 → 11.6 MiB, +6.55% |

## Notes

- Every rendering, snapshot, opened-discovery, and row-measure gain from Blocks 1–6
  survives `#506`’s Linux changes on APFS, with peak RSS cut by 19%–54% on all
  index-retaining jobs.
- `render-json` shows the same discard-writer component artifact as Linux `exp-250`
  (+12.44% component, −9.33% wall); writing real JSON to disk on `linux-v6.12` is
  −13.17% wall faster (see
  [macos-cli-shapes.txt](evidence/exp-262/macos-cli-shapes.txt)).
- `aggregate-summary` shows a small +1.77% wall (+5.6 ms) and +0.8 MiB RSS delta under
  uncontrolled load (`load_1m` 13.9–25.4) while user CPU drops −14.70%; `default-tree`
  spans zero (+1.66% [−3.91%, +5.13%], user CPU −12.50%).
