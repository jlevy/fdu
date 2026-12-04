---
title: macOS empty token sink timing inconclusive on the re-registered tree
softschema:
  contract: fdu.performance:Experiment/v1
  schema: experiment.schema.yaml
  envelope: experiment
  status: enforced
experiment:
  id: exp-235
  title: macOS empty token sink timing inconclusive on the re-registered tree
  date: "2026-12-04"
  hypotheses: []
  subject:
    tree_label: fdu-6973c3e4
    tree_root_id: 1cea5d343bff3a00c37db3c78dc0851715c8fe05f2388ea1820acbfd12d1ffee
    tree_engine_digest: c832fc0915c9d573a17a15461b0d2c09c246481ac1919c60c38d90acda364f1f
    tree_provenance: "Git archive from jlevy/fdu commit 6973c3e4c8545b05bee536f44f5ba91fd32bd595, extracted to a dedicated reference directory. An independent byte comparison verified all 1,307 file payloads and paths."
    tree_reconstructible: true
    tree_entries: 1533
    tree_directories: 226
    tree_files: 1307
    tree_symlinks: 0
    tree_apparent_bytes: 42944094
    tree_allocated_bytes: 45830144
    tree_max_depth: 8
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
    control: "6973c3e4 exact parent, release probe SHA-256 27b8d9bbe0f1463d2414a03797725b5f22d9896ea35c02ec366c913d439f9221"
    candidate: "6de5a87e isolated empty token sink, release probe SHA-256 a773297352de9d465affe62140c3a4f3edc4b25d26a62b33fc54e060ed25d789"
    control_binary:
      name: control
      sha256: 27b8d9bbe0f1463d2414a03797725b5f22d9896ea35c02ec366c913d439f9221
      size_bytes: 4075168
      args: []
    candidate_binary:
      name: candidate
      sha256: a773297352de9d465affe62140c3a4f3edc4b25d26a62b33fc54e060ed25d789
      size_bytes: 4075168
      args: []
    toolchain: rustc 1.100.0 (0ef1bc386 2026-11-09)
    build_profile: release
    campaign_stage: held-out
    confidence_interval: paired-bootstrap-median-95-v1
    stopping_rule: fixed-N-no-optional-stopping-v1
    run_artifact: docs/project/experiments/evidence/exp-235/run.json.gz
  results:
    - job: all-units-cache-hit
      start_state: warm
      invalid_samples: 4
      metrics:
        wall_ns:
          control_median: 12004833.0
          candidate_median: 12146834.0
          control_p95_over_median: 1.087
          candidate_p95_over_median: 1.096
          change_pct: 1.298
          ci95_low_pct: -1.712
          ci95_high_pct: 3.062
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 17
        component_ns:
          control_median: 5166125.0
          candidate_median: 5224416.0
          control_p95_over_median: 1.018
          candidate_p95_over_median: 1.028
          change_pct: 0.746
          ci95_low_pct: 0.338
          ci95_high_pct: 1.588
          significant: false
          passes_acceptance: false
          ci_excludes_zero: true
          direction: regressed
          noninferiority: noninferior
          pairs: 17
        cpu_ns:
          control_median: 10443000.0
          candidate_median: 10446000.0
          control_p95_over_median: 1.013
          candidate_p95_over_median: 1.008
          change_pct: 0.124
          ci95_low_pct: -1.343
          ci95_high_pct: 3.944
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 17
        user_cpu_ns:
          control_median: 8248000.0
          candidate_median: 8276000.0
          control_p95_over_median: 1.013
          candidate_p95_over_median: 1.013
          change_pct: 0.474
          ci95_low_pct: -0.265
          ci95_high_pct: 0.753
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 17
        system_cpu_ns:
          control_median: 2111000.0
          candidate_median: 2151000.0
          control_p95_over_median: 1.076
          candidate_p95_over_median: 1.033
          change_pct: -0.484
          ci95_low_pct: -4.848
          ci95_high_pct: 17.13
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 17
        blocked_ns:
          control_median: 1708750.0
          candidate_median: 1663459.0
          control_p95_over_median: 1.767
          candidate_p95_over_median: 1.846
          change_pct: -4.592
          ci95_low_pct: -9.067
          ci95_high_pct: 9.915
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 17
        peak_rss_bytes:
          control_median: 6782976.0
          candidate_median: 6766592.0
          control_p95_over_median: 1.007
          candidate_p95_over_median: 1.007
          change_pct: 0.0
          ci95_low_pct: -0.723
          ci95_high_pct: 0.243
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 17
      qualification:
        campaign_stage: held-out
        classification: inconclusive
        confirmable: false
        major_fault_delta_limit: 0.0
        noninferiority_margin_pct: 3.0
        reasons:
          - held-out wall evidence does not contain every fixed-N pair
          - cpu_ns does not contain every fixed-N pair
          - system_cpu_ns does not contain every fixed-N pair
          - peak_rss_bytes does not contain every fixed-N pair
          - minor_faults does not contain every fixed-N pair
          - voluntary_context_switches does not contain every fixed-N pair
          - involuntary_context_switches does not contain every fixed-N pair
          - major_faults does not contain every fixed-N pair
          - major_faults is missing a paired absolute interval
        resource_limits_pct:
          cpu_ns: 50.0
          involuntary_context_switches: 50.0
          minor_faults: 10.0
          peak_rss_bytes: 5.0
          system_cpu_ns: 75.0
          voluntary_context_switches: 50.0
        resources:
          cpu_ns: inconclusive
          involuntary_context_switches: inconclusive
          major_faults: inconclusive
          minor_faults: inconclusive
          peak_rss_bytes: inconclusive
          system_cpu_ns: inconclusive
          voluntary_context_switches: inconclusive
        policy_stable: null
        policy_rule: null
    - job: code-sloc
      start_state: cold
      invalid_samples: 13
      metrics:
        wall_ns:
          control_median: 63463666.5
          candidate_median: 63644458.0
          control_p95_over_median: 1.02
          candidate_p95_over_median: 1.021
          change_pct: -2.033
          ci95_low_pct: -3.031
          ci95_high_pct: 6.319
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 11
        component_ns:
          control_median: 50430625.0
          candidate_median: 50215250.0
          control_p95_over_median: 1.013
          candidate_p95_over_median: 1.029
          change_pct: -1.515
          ci95_low_pct: -1.664
          ci95_high_pct: 5.469
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 11
        cpu_ns:
          control_median: 475415500.0
          candidate_median: 480095000.0
          control_p95_over_median: 1.031
          candidate_p95_over_median: 1.052
          change_pct: 1.578
          ci95_low_pct: -2.509
          ci95_high_pct: 4.525
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 11
        user_cpu_ns:
          control_median: 267110000.0
          candidate_median: 270381000.0
          control_p95_over_median: 1.007
          candidate_p95_over_median: 1.02
          change_pct: 1.49
          ci95_low_pct: 0.362
          ci95_high_pct: 2.324
          significant: false
          passes_acceptance: false
          ci_excludes_zero: true
          direction: regressed
          noninferiority: noninferior
          pairs: 11
        system_cpu_ns:
          control_median: 206800500.0
          candidate_median: 209391000.0
          control_p95_over_median: 1.079
          candidate_p95_over_median: 1.095
          change_pct: 3.716
          ci95_low_pct: -6.118
          ci95_high_pct: 6.181
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 11
        peak_rss_bytes:
          control_median: 10297344.0
          candidate_median: 10125312.0
          control_p95_over_median: 1.017
          candidate_p95_over_median: 1.018
          change_pct: -1.268
          ci95_low_pct: -3.055
          ci95_high_pct: -0.163
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: noninferior
          pairs: 11
      qualification:
        campaign_stage: held-out
        classification: inconclusive
        confirmable: false
        major_fault_delta_limit: 0.0
        noninferiority_margin_pct: 3.0
        reasons:
          - held-out wall evidence does not contain every fixed-N pair
          - cpu_ns does not contain every fixed-N pair
          - system_cpu_ns does not contain every fixed-N pair
          - peak_rss_bytes does not contain every fixed-N pair
          - minor_faults does not contain every fixed-N pair
          - voluntary_context_switches does not contain every fixed-N pair
          - involuntary_context_switches does not contain every fixed-N pair
          - major_faults does not contain every fixed-N pair
          - major_faults is missing a paired absolute interval
        resource_limits_pct:
          cpu_ns: 50.0
          involuntary_context_switches: 50.0
          minor_faults: 10.0
          peak_rss_bytes: 5.0
          system_cpu_ns: 75.0
          voluntary_context_switches: 50.0
        resources:
          cpu_ns: inconclusive
          involuntary_context_switches: inconclusive
          major_faults: inconclusive
          minor_faults: inconclusive
          peak_rss_bytes: inconclusive
          system_cpu_ns: inconclusive
          voluntary_context_switches: inconclusive
        policy_stable: null
        policy_rule: null
    - job: code-sloc-cache-hit
      start_state: warm
      invalid_samples: 9
      metrics:
        wall_ns:
          control_median: 12266916.0
          candidate_median: 12424479.0
          control_p95_over_median: 1.063
          candidate_p95_over_median: 1.038
          change_pct: 1.451
          ci95_low_pct: -4.838
          ci95_high_pct: 2.749
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 12
        component_ns:
          control_median: 5009792.0
          candidate_median: 5056291.5
          control_p95_over_median: 1.03
          candidate_p95_over_median: 1.046
          change_pct: -0.243
          ci95_low_pct: -0.551
          ci95_high_pct: 1.527
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 12
        cpu_ns:
          control_median: 10504000.0
          candidate_median: 10508500.0
          control_p95_over_median: 1.009
          candidate_p95_over_median: 1.024
          change_pct: -0.421
          ci95_low_pct: -1.951
          ci95_high_pct: 0.752
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 12
        user_cpu_ns:
          control_median: 8130000.0
          candidate_median: 8143500.0
          control_p95_over_median: 1.013
          candidate_p95_over_median: 1.023
          change_pct: 0.202
          ci95_low_pct: -0.501
          ci95_high_pct: 1.139
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 12
        system_cpu_ns:
          control_median: 2294000.0
          candidate_median: 2270000.0
          control_p95_over_median: 1.121
          candidate_p95_over_median: 1.162
          change_pct: -2.943
          ci95_low_pct: -15.82
          ci95_high_pct: 4.208
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 12
        blocked_ns:
          control_median: 1667125.0
          candidate_median: 1917541.5
          control_p95_over_median: 1.843
          candidate_p95_over_median: 1.215
          change_pct: 12.113
          ci95_low_pct: -18.705
          ci95_high_pct: 29.138
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 12
        peak_rss_bytes:
          control_median: 6782976.0
          candidate_median: 6717440.0
          control_p95_over_median: 1.012
          candidate_p95_over_median: 1.022
          change_pct: -1.199
          ci95_low_pct: -1.814
          ci95_high_pct: -0.484
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: noninferior
          pairs: 12
      qualification:
        campaign_stage: held-out
        classification: inconclusive
        confirmable: false
        major_fault_delta_limit: 0.0
        noninferiority_margin_pct: 3.0
        reasons:
          - held-out wall evidence does not contain every fixed-N pair
          - cpu_ns does not contain every fixed-N pair
          - system_cpu_ns does not contain every fixed-N pair
          - peak_rss_bytes does not contain every fixed-N pair
          - minor_faults does not contain every fixed-N pair
          - voluntary_context_switches does not contain every fixed-N pair
          - involuntary_context_switches does not contain every fixed-N pair
          - major_faults does not contain every fixed-N pair
          - major_faults is missing a paired absolute interval
        resource_limits_pct:
          cpu_ns: 50.0
          involuntary_context_switches: 50.0
          minor_faults: 10.0
          peak_rss_bytes: 5.0
          system_cpu_ns: 75.0
          voluntary_context_switches: 50.0
        resources:
          cpu_ns: inconclusive
          involuntary_context_switches: inconclusive
          major_faults: inconclusive
          minor_faults: inconclusive
          peak_rss_bytes: inconclusive
          system_cpu_ns: inconclusive
          voluntary_context_switches: inconclusive
        policy_stable: null
        policy_rule: null
    - job: default-tree
      start_state: warm
      invalid_samples: 26
      metrics:
        wall_ns:
          control_median: 10876916.5
          candidate_median: 11002520.5
          control_p95_over_median: 1.088
          candidate_p95_over_median: 1.056
          change_pct: 3.743
          ci95_low_pct: -1.633
          ci95_high_pct: 10.048
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 5
        component_ns:
          control_median: 6019895.5
          candidate_median: 6571312.5
          control_p95_over_median: 1.181
          candidate_p95_over_median: 1.1
          change_pct: 13.79
          ci95_low_pct: 6.255
          ci95_high_pct: 14.891
          significant: false
          passes_acceptance: false
          ci_excludes_zero: true
          direction: regressed
          noninferiority: inferior
          pairs: 5
        cpu_ns:
          control_median: 35067500.0
          candidate_median: 38855500.0
          control_p95_over_median: 1.191
          candidate_p95_over_median: 1.091
          change_pct: 14.317
          ci95_low_pct: 5.889
          ci95_high_pct: 16.282
          significant: false
          passes_acceptance: false
          ci_excludes_zero: true
          direction: regressed
          noninferiority: inferior
          pairs: 5
        user_cpu_ns:
          control_median: 3671500.0
          candidate_median: 3667500.0
          control_p95_over_median: 1.028
          candidate_p95_over_median: 1.014
          change_pct: -0.027
          ci95_low_pct: -0.739
          ci95_high_pct: 1.919
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 5
        system_cpu_ns:
          control_median: 31453500.0
          candidate_median: 35224000.0
          control_p95_over_median: 1.208
          candidate_p95_over_median: 1.099
          change_pct: 15.732
          ci95_low_pct: 6.54
          ci95_high_pct: 18.376
          significant: false
          passes_acceptance: false
          ci_excludes_zero: true
          direction: regressed
          noninferiority: inferior
          pairs: 5
        peak_rss_bytes:
          control_median: 4767744.0
          candidate_median: 4816896.0
          control_p95_over_median: 1.01
          candidate_p95_over_median: 1.003
          change_pct: 1.031
          ci95_low_pct: 0.0
          ci95_high_pct: 1.736
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 5
      qualification:
        campaign_stage: held-out
        classification: inconclusive
        confirmable: false
        major_fault_delta_limit: 0.0
        noninferiority_margin_pct: 3.0
        reasons:
          - held-out wall evidence does not contain every fixed-N pair
          - cpu_ns does not contain every fixed-N pair
          - system_cpu_ns does not contain every fixed-N pair
          - peak_rss_bytes does not contain every fixed-N pair
          - minor_faults does not contain every fixed-N pair
          - voluntary_context_switches does not contain every fixed-N pair
          - involuntary_context_switches does not contain every fixed-N pair
          - major_faults does not contain every fixed-N pair
          - major_faults is missing a paired absolute interval
        resource_limits_pct:
          cpu_ns: 50.0
          involuntary_context_switches: 50.0
          minor_faults: 10.0
          peak_rss_bytes: 5.0
          system_cpu_ns: 75.0
          voluntary_context_switches: 50.0
        resources:
          cpu_ns: inconclusive
          involuntary_context_switches: inconclusive
          major_faults: inconclusive
          minor_faults: inconclusive
          peak_rss_bytes: inconclusive
          system_cpu_ns: inconclusive
          voluntary_context_switches: inconclusive
        policy_stable: null
        policy_rule: null
    - job: default-tree-first
      start_state: cold
      invalid_samples: 10
      metrics:
        wall_ns:
          control_median: 10196125.0
          candidate_median: 10195958.0
          control_p95_over_median: 1.077
          candidate_p95_over_median: 1.071
          change_pct: -0.492
          ci95_low_pct: -2.369
          ci95_high_pct: 1.832
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 14
        component_ns:
          control_median: 5370791.0
          candidate_median: 5399916.0
          control_p95_over_median: 1.111
          candidate_p95_over_median: 1.099
          change_pct: -1.03
          ci95_low_pct: -4.218
          ci95_high_pct: 4.101
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 14
        cpu_ns:
          control_median: 31968000.0
          candidate_median: 31845000.0
          control_p95_over_median: 1.101
          candidate_p95_over_median: 1.092
          change_pct: 0.051
          ci95_low_pct: -4.1
          ci95_high_pct: 2.577
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 14
        user_cpu_ns:
          control_median: 3710000.0
          candidate_median: 3728000.0
          control_p95_over_median: 1.033
          candidate_p95_over_median: 1.03
          change_pct: 1.133
          ci95_low_pct: -1.184
          ci95_high_pct: 2.075
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 14
        system_cpu_ns:
          control_median: 28206000.0
          candidate_median: 27988000.0
          control_p95_over_median: 1.116
          candidate_p95_over_median: 1.114
          change_pct: 0.118
          ci95_low_pct: -4.742
          ci95_high_pct: 2.803
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 14
        peak_rss_bytes:
          control_median: 4767744.0
          candidate_median: 4800512.0
          control_p95_over_median: 1.01
          candidate_p95_over_median: 1.007
          change_pct: 0.69
          ci95_low_pct: 0.342
          ci95_high_pct: 0.867
          significant: false
          passes_acceptance: false
          ci_excludes_zero: true
          direction: regressed
          noninferiority: noninferior
          pairs: 14
      qualification:
        campaign_stage: held-out
        classification: inconclusive
        confirmable: false
        major_fault_delta_limit: 0.0
        noninferiority_margin_pct: 3.0
        reasons:
          - held-out wall evidence does not contain every fixed-N pair
          - cpu_ns does not contain every fixed-N pair
          - system_cpu_ns does not contain every fixed-N pair
          - peak_rss_bytes does not contain every fixed-N pair
          - minor_faults does not contain every fixed-N pair
          - voluntary_context_switches does not contain every fixed-N pair
          - involuntary_context_switches does not contain every fixed-N pair
          - major_faults does not contain every fixed-N pair
          - major_faults is missing a paired absolute interval
        resource_limits_pct:
          cpu_ns: 50.0
          involuntary_context_switches: 50.0
          minor_faults: 10.0
          peak_rss_bytes: 5.0
          system_cpu_ns: 75.0
          voluntary_context_switches: 50.0
        resources:
          cpu_ns: inconclusive
          involuntary_context_switches: inconclusive
          major_faults: inconclusive
          minor_faults: inconclusive
          peak_rss_bytes: inconclusive
          system_cpu_ns: inconclusive
          voluntary_context_switches: inconclusive
        policy_stable: null
        policy_rule: null
    - job: markdown-prose
      start_state: cold
      invalid_samples: 14
      metrics:
        wall_ns:
          control_median: 59647854.5
          candidate_median: 59917500.0
          control_p95_over_median: 1.026
          candidate_p95_over_median: 1.041
          change_pct: -0.363
          ci95_low_pct: -1.761
          ci95_high_pct: 0.875
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 12
        component_ns:
          control_median: 46732208.5
          candidate_median: 47197083.5
          control_p95_over_median: 1.032
          candidate_p95_over_median: 1.051
          change_pct: -1.002
          ci95_low_pct: -2.368
          ci95_high_pct: 1.837
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 12
        cpu_ns:
          control_median: 453067000.0
          candidate_median: 440638000.0
          control_p95_over_median: 1.026
          candidate_p95_over_median: 1.059
          change_pct: -1.709
          ci95_low_pct: -5.984
          ci95_high_pct: 0.749
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 12
        user_cpu_ns:
          control_median: 254285000.0
          candidate_median: 254846500.0
          control_p95_over_median: 1.01
          candidate_p95_over_median: 1.01
          change_pct: 0.091
          ci95_low_pct: -0.462
          ci95_high_pct: 0.631
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 12
        system_cpu_ns:
          control_median: 199886500.0
          candidate_median: 184816500.0
          control_p95_over_median: 1.08
          candidate_p95_over_median: 1.152
          change_pct: -2.945
          ci95_low_pct: -14.89
          ci95_high_pct: 2.232
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 12
        peak_rss_bytes:
          control_median: 18391040.0
          candidate_median: 18882560.0
          control_p95_over_median: 1.057
          candidate_p95_over_median: 1.05
          change_pct: 1.808
          ci95_low_pct: -0.835
          ci95_high_pct: 6.291
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 12
      qualification:
        campaign_stage: held-out
        classification: inconclusive
        confirmable: false
        major_fault_delta_limit: 0.0
        noninferiority_margin_pct: 3.0
        reasons:
          - held-out wall evidence does not contain every fixed-N pair
          - cpu_ns does not contain every fixed-N pair
          - system_cpu_ns does not contain every fixed-N pair
          - peak_rss_bytes does not contain every fixed-N pair
          - minor_faults does not contain every fixed-N pair
          - voluntary_context_switches does not contain every fixed-N pair
          - involuntary_context_switches does not contain every fixed-N pair
          - major_faults does not contain every fixed-N pair
          - major_faults is missing a paired absolute interval
        resource_limits_pct:
          cpu_ns: 50.0
          involuntary_context_switches: 50.0
          minor_faults: 10.0
          peak_rss_bytes: 5.0
          system_cpu_ns: 75.0
          voluntary_context_switches: 50.0
        resources:
          cpu_ns: inconclusive
          involuntary_context_switches: inconclusive
          major_faults: inconclusive
          minor_faults: inconclusive
          peak_rss_bytes: inconclusive
          system_cpu_ns: inconclusive
          voluntary_context_switches: inconclusive
        policy_stable: null
        policy_rule: null
    - job: text-prose
      start_state: cold
      invalid_samples: 5
      metrics:
        wall_ns:
          control_median: 59652458.0
          candidate_median: 59807833.5
          control_p95_over_median: 1.047
          candidate_p95_over_median: 1.032
          change_pct: -0.909
          ci95_low_pct: -2.699
          ci95_high_pct: 1.278
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 16
        component_ns:
          control_median: 46760000.0
          candidate_median: 46958187.5
          control_p95_over_median: 1.058
          candidate_p95_over_median: 1.044
          change_pct: -1.049
          ci95_low_pct: -2.29
          ci95_high_pct: 1.88
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 16
        cpu_ns:
          control_median: 450914000.0
          candidate_median: 447159500.0
          control_p95_over_median: 1.028
          candidate_p95_over_median: 1.037
          change_pct: -0.602
          ci95_low_pct: -3.198
          ci95_high_pct: 1.272
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 16
        user_cpu_ns:
          control_median: 253202000.0
          candidate_median: 252748500.0
          control_p95_over_median: 1.005
          candidate_p95_over_median: 1.013
          change_pct: 0.179
          ci95_low_pct: -0.427
          ci95_high_pct: 1.046
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 16
        system_cpu_ns:
          control_median: 199464000.0
          candidate_median: 193885500.0
          control_p95_over_median: 1.054
          candidate_p95_over_median: 1.082
          change_pct: -1.228
          ci95_low_pct: -7.518
          ci95_high_pct: 1.116
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 16
        peak_rss_bytes:
          control_median: 19054592.0
          candidate_median: 19070976.0
          control_p95_over_median: 1.015
          candidate_p95_over_median: 1.043
          change_pct: -0.344
          ci95_low_pct: -3.023
          ci95_high_pct: 1.796
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 16
      qualification:
        campaign_stage: held-out
        classification: inconclusive
        confirmable: false
        major_fault_delta_limit: 0.0
        noninferiority_margin_pct: 3.0
        reasons:
          - held-out wall evidence does not contain every fixed-N pair
          - cpu_ns does not contain every fixed-N pair
          - system_cpu_ns does not contain every fixed-N pair
          - peak_rss_bytes does not contain every fixed-N pair
          - minor_faults does not contain every fixed-N pair
          - voluntary_context_switches does not contain every fixed-N pair
          - involuntary_context_switches does not contain every fixed-N pair
          - major_faults does not contain every fixed-N pair
          - major_faults is missing a paired absolute interval
        resource_limits_pct:
          cpu_ns: 50.0
          involuntary_context_switches: 50.0
          minor_faults: 10.0
          peak_rss_bytes: 5.0
          system_cpu_ns: 75.0
          voluntary_context_switches: 50.0
        resources:
          cpu_ns: inconclusive
          involuntary_context_switches: inconclusive
          major_faults: inconclusive
          minor_faults: inconclusive
          peak_rss_bytes: inconclusive
          system_cpu_ns: inconclusive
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
    decision: blocked
    primary_job: default-tree-first
    primary_metric: wall_ns
    change_pct: -0.492
    reason: "The newly registered metadata fingerprint stayed exact, while 81 of 280 timed samples exceeded the 25% quiet-host CPU budget. Every job lost samples. Timing from the remaining results does not decide noninferiority."
    commit: null
    kept: neither
---
# macOS empty token sink timing inconclusive on the re-registered tree

## Hypothesis

—: *state what you expected to be slow, why, and which metric would move.*

## What was tried

*The smallest change that tests the hypothesis.*

## What the numbers said

*Read the tables in the frontmatter.
Say what surprised you.*

## Verdict

**BLOCKED** — The newly registered metadata fingerprint stayed exact, while 81 of 280
timed samples exceeded the 25% quiet-host CPU budget.
Every job lost samples.
Timing from the remaining results does not decide noninferiority.
