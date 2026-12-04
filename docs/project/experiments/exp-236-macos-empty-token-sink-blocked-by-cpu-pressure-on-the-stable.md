---
title: macOS empty token sink blocked by CPU pressure on the stable corpus
softschema:
  contract: fdu.performance:Experiment/v1
  schema: experiment.schema.yaml
  envelope: experiment
  status: enforced
experiment:
  id: exp-236
  title: macOS empty token sink blocked by CPU pressure on the stable corpus
  date: "2026-12-04"
  hypotheses: []
  subject:
    tree_label: fdu-6973c3e4
    tree_root_id: 1cea5d343bff3a00c37db3c78dc0851715c8fe05f2388ea1820acbfd12d1ffee
    tree_engine_digest: c832fc0915c9d573a17a15461b0d2c09c246481ac1919c60c38d90acda364f1f
    tree_provenance: An independently byte-verified Git archive of jlevy/fdu commit 6973c3e4c8545b05bee536f44f5ba91fd32bd595 on the same frozen metadata baseline as exp-235.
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
    run_artifact: docs/project/experiments/evidence/exp-236/run.json.gz
  results:
    - job: all-units-cache-hit
      start_state: warm
      invalid_samples: 2
      metrics:
        wall_ns:
          control_median: 11883000.0
          candidate_median: 11668834.0
          control_p95_over_median: 2.151
          candidate_p95_over_median: 1.037
          change_pct: -1.511
          ci95_low_pct: -4.778
          ci95_high_pct: 0.686
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 18
        component_ns:
          control_median: 5195833.0
          candidate_median: 5242125.0
          control_p95_over_median: 1.034
          candidate_p95_over_median: 1.013
          change_pct: 0.879
          ci95_low_pct: -1.189
          ci95_high_pct: 1.537
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 18
        cpu_ns:
          control_median: 10453000.0
          candidate_median: 10458000.0
          control_p95_over_median: 1.025
          candidate_p95_over_median: 1.002
          change_pct: 0.005
          ci95_low_pct: -0.739
          ci95_high_pct: 0.518
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 18
        user_cpu_ns:
          control_median: 8272000.0
          candidate_median: 8285000.0
          control_p95_over_median: 1.017
          candidate_p95_over_median: 1.005
          change_pct: 0.285
          ci95_low_pct: -0.577
          ci95_high_pct: 0.491
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 18
        system_cpu_ns:
          control_median: 2199000.0
          candidate_median: 2163000.0
          control_p95_over_median: 1.046
          candidate_p95_over_median: 1.021
          change_pct: -1.315
          ci95_low_pct: -3.712
          ci95_high_pct: 6.344
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 18
        blocked_ns:
          control_median: 1428208.0
          candidate_median: 1241583.0
          control_p95_over_median: 10.622
          candidate_p95_over_median: 1.313
          change_pct: -16.721
          ci95_low_pct: -27.806
          ci95_high_pct: 7.041
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 18
        peak_rss_bytes:
          control_median: 6799360.0
          candidate_median: 6750208.0
          control_p95_over_median: 1.055
          candidate_p95_over_median: 1.005
          change_pct: -0.726
          ci95_low_pct: -1.569
          ci95_high_pct: -0.241
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: noninferior
          pairs: 18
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
      invalid_samples: 2
      metrics:
        wall_ns:
          control_median: 62467374.5
          candidate_median: 62918958.5
          control_p95_over_median: 1.018
          candidate_p95_over_median: 1.053
          change_pct: 1.344
          ci95_low_pct: 0.551
          ci95_high_pct: 2.405
          significant: false
          passes_acceptance: false
          ci_excludes_zero: true
          direction: regressed
          noninferiority: noninferior
          pairs: 18
        component_ns:
          control_median: 50221854.0
          candidate_median: 50641729.5
          control_p95_over_median: 1.028
          candidate_p95_over_median: 1.027
          change_pct: 1.686
          ci95_low_pct: 0.789
          ci95_high_pct: 2.56
          significant: false
          passes_acceptance: false
          ci_excludes_zero: true
          direction: regressed
          noninferiority: noninferior
          pairs: 18
        cpu_ns:
          control_median: 493863000.0
          candidate_median: 494817500.0
          control_p95_over_median: 1.019
          candidate_p95_over_median: 1.015
          change_pct: 0.63
          ci95_low_pct: -2.828
          ci95_high_pct: 1.555
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 18
        user_cpu_ns:
          control_median: 272142000.0
          candidate_median: 276423000.0
          control_p95_over_median: 1.007
          candidate_p95_over_median: 1.009
          change_pct: 1.726
          ci95_low_pct: 1.226
          ci95_high_pct: 2.519
          significant: false
          passes_acceptance: false
          ci_excludes_zero: true
          direction: regressed
          noninferiority: noninferior
          pairs: 18
        system_cpu_ns:
          control_median: 221590000.0
          candidate_median: 217122500.0
          control_p95_over_median: 1.039
          candidate_p95_over_median: 1.035
          change_pct: 0.106
          ci95_low_pct: -9.552
          ci95_high_pct: 0.526
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 18
        peak_rss_bytes:
          control_median: 10362880.0
          candidate_median: 10182656.0
          control_p95_over_median: 1.023
          candidate_p95_over_median: 1.015
          change_pct: -1.712
          ci95_low_pct: -3.282
          ci95_high_pct: 0.001
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 18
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
          control_median: 11705250.0
          candidate_median: 11676833.5
          control_p95_over_median: 1.044
          candidate_p95_over_median: 1.033
          change_pct: -0.157
          ci95_low_pct: -1.383
          ci95_high_pct: 0.509
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 13
        component_ns:
          control_median: 4946125.0
          candidate_median: 4975396.0
          control_p95_over_median: 1.034
          candidate_p95_over_median: 1.016
          change_pct: 0.532
          ci95_low_pct: 0.221
          ci95_high_pct: 1.071
          significant: false
          passes_acceptance: false
          ci_excludes_zero: true
          direction: regressed
          noninferiority: noninferior
          pairs: 13
        cpu_ns:
          control_median: 9950000.0
          candidate_median: 9930500.0
          control_p95_over_median: 1.052
          candidate_p95_over_median: 1.019
          change_pct: 0.219
          ci95_low_pct: -1.369
          ci95_high_pct: 0.909
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 13
        user_cpu_ns:
          control_median: 8073000.0
          candidate_median: 8070500.0
          control_p95_over_median: 1.01
          candidate_p95_over_median: 1.011
          change_pct: 0.124
          ci95_low_pct: -0.222
          ci95_high_pct: 0.236
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 13
        system_cpu_ns:
          control_median: 1874000.0
          candidate_median: 1846000.0
          control_p95_over_median: 1.234
          candidate_p95_over_median: 1.108
          change_pct: -1.396
          ci95_low_pct: -5.524
          ci95_high_pct: 2.865
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 13
        blocked_ns:
          control_median: 1781459.0
          candidate_median: 1766270.5
          control_p95_over_median: 1.054
          candidate_p95_over_median: 1.04
          change_pct: -0.875
          ci95_low_pct: -5.113
          ci95_high_pct: 2.438
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 13
        peak_rss_bytes:
          control_median: 6782976.0
          candidate_median: 6701056.0
          control_p95_over_median: 1.002
          candidate_p95_over_median: 1.012
          change_pct: -0.725
          ci95_low_pct: -1.214
          ci95_high_pct: -0.243
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: noninferior
          pairs: 13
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
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 9983937.5
          candidate_median: 10154083.5
          control_p95_over_median: 1.073
          candidate_p95_over_median: 1.075
          change_pct: 1.602
          ci95_low_pct: -0.669
          ci95_high_pct: 3.847
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 20
        component_ns:
          control_median: 5369771.5
          candidate_median: 5549438.0
          control_p95_over_median: 1.13
          candidate_p95_over_median: 1.072
          change_pct: 1.669
          ci95_low_pct: -1.859
          ci95_high_pct: 5.001
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 20
        cpu_ns:
          control_median: 31480000.0
          candidate_median: 32769500.0
          control_p95_over_median: 1.143
          candidate_p95_over_median: 1.048
          change_pct: 1.518
          ci95_low_pct: -2.623
          ci95_high_pct: 5.68
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 20
        user_cpu_ns:
          control_median: 3733500.0
          candidate_median: 3696000.0
          control_p95_over_median: 1.153
          candidate_p95_over_median: 1.151
          change_pct: -1.549
          ci95_low_pct: -2.722
          ci95_high_pct: 0.988
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 20
        system_cpu_ns:
          control_median: 27760500.0
          candidate_median: 29068000.0
          control_p95_over_median: 1.159
          candidate_p95_over_median: 1.052
          change_pct: 2.141
          ci95_low_pct: -2.426
          ci95_high_pct: 5.587
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 20
        peak_rss_bytes:
          control_median: 4784128.0
          candidate_median: 4808704.0
          control_p95_over_median: 1.014
          candidate_p95_over_median: 1.009
          change_pct: 0.683
          ci95_low_pct: 0.001
          ci95_high_pct: 1.027
          significant: false
          passes_acceptance: false
          ci_excludes_zero: true
          direction: regressed
          noninferiority: noninferior
          pairs: 20
      qualification:
        campaign_stage: held-out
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
    - job: default-tree-first
      start_state: cold
      invalid_samples: 5
      metrics:
        wall_ns:
          control_median: 10420459.0
          candidate_median: 10167541.5
          control_p95_over_median: 1.056
          candidate_p95_over_median: 1.022
          change_pct: -1.024
          ci95_low_pct: -3.223
          ci95_high_pct: 2.666
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 16
        component_ns:
          control_median: 5517709.0
          candidate_median: 5595354.0
          control_p95_over_median: 1.114
          candidate_p95_over_median: 1.041
          change_pct: 2.854
          ci95_low_pct: -2.256
          ci95_high_pct: 7.442
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 16
        cpu_ns:
          control_median: 32787000.0
          candidate_median: 32730000.0
          control_p95_over_median: 1.097
          candidate_p95_over_median: 1.048
          change_pct: 2.73
          ci95_low_pct: -3.642
          ci95_high_pct: 7.901
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 16
        user_cpu_ns:
          control_median: 3711000.0
          candidate_median: 3722500.0
          control_p95_over_median: 1.019
          candidate_p95_over_median: 1.03
          change_pct: -0.404
          ci95_low_pct: -1.223
          ci95_high_pct: 1.455
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 16
        system_cpu_ns:
          control_median: 28982000.0
          candidate_median: 29075000.0
          control_p95_over_median: 1.115
          candidate_p95_over_median: 1.05
          change_pct: 3.374
          ci95_low_pct: -4.292
          ci95_high_pct: 8.757
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 16
        peak_rss_bytes:
          control_median: 4767744.0
          candidate_median: 4775936.0
          control_p95_over_median: 1.01
          candidate_p95_over_median: 1.009
          change_pct: 0.0
          ci95_low_pct: -0.34
          ci95_high_pct: 1.027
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
    - job: markdown-prose
      start_state: cold
      invalid_samples: 5
      metrics:
        wall_ns:
          control_median: 60829270.5
          candidate_median: 60529875.0
          control_p95_over_median: 1.075
          candidate_p95_over_median: 1.043
          change_pct: -1.47
          ci95_low_pct: -4.33
          ci95_high_pct: -0.555
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: noninferior
          pairs: 15
        component_ns:
          control_median: 48285479.5
          candidate_median: 48091791.0
          control_p95_over_median: 1.105
          candidate_p95_over_median: 1.05
          change_pct: -1.894
          ci95_low_pct: -4.646
          ci95_high_pct: -0.183
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: noninferior
          pairs: 15
        cpu_ns:
          control_median: 460665000.0
          candidate_median: 460905000.0
          control_p95_over_median: 1.069
          candidate_p95_over_median: 1.052
          change_pct: 1.694
          ci95_low_pct: -5.423
          ci95_high_pct: 3.476
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 15
        user_cpu_ns:
          control_median: 259478000.0
          candidate_median: 259726000.0
          control_p95_over_median: 1.009
          candidate_p95_over_median: 1.013
          change_pct: -0.197
          ci95_low_pct: -0.363
          ci95_high_pct: 0.207
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 15
        system_cpu_ns:
          control_median: 203557500.0
          candidate_median: 197693000.0
          control_p95_over_median: 1.131
          candidate_p95_over_median: 1.139
          change_pct: 3.446
          ci95_low_pct: -11.671
          ci95_high_pct: 8.161
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 15
        peak_rss_bytes:
          control_median: 18726912.0
          candidate_median: 19087360.0
          control_p95_over_median: 1.076
          candidate_p95_over_median: 1.052
          change_pct: 2.443
          ci95_low_pct: -2.831
          ci95_high_pct: 7.136
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 15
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
      invalid_samples: 3
      metrics:
        wall_ns:
          control_median: 60175417.0
          candidate_median: 60899333.5
          control_p95_over_median: 1.049
          candidate_p95_over_median: 1.041
          change_pct: 0.2
          ci95_low_pct: -1.233
          ci95_high_pct: 1.439
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 18
        component_ns:
          control_median: 47480292.0
          candidate_median: 48514437.5
          control_p95_over_median: 1.069
          candidate_p95_over_median: 1.041
          change_pct: 0.888
          ci95_low_pct: -1.932
          ci95_high_pct: 2.659
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 18
        cpu_ns:
          control_median: 470762000.0
          candidate_median: 467022500.0
          control_p95_over_median: 1.055
          candidate_p95_over_median: 1.061
          change_pct: 0.651
          ci95_low_pct: -1.463
          ci95_high_pct: 2.267
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 18
        user_cpu_ns:
          control_median: 258923000.0
          candidate_median: 260257500.0
          control_p95_over_median: 1.017
          candidate_p95_over_median: 1.011
          change_pct: 0.295
          ci95_low_pct: -0.221
          ci95_high_pct: 0.763
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 18
        system_cpu_ns:
          control_median: 210467000.0
          candidate_median: 207421000.0
          control_p95_over_median: 1.129
          candidate_p95_over_median: 1.145
          change_pct: 1.493
          ci95_low_pct: -3.711
          ci95_high_pct: 5.049
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 18
        peak_rss_bytes:
          control_median: 18841600.0
          candidate_median: 18833408.0
          control_p95_over_median: 1.044
          candidate_p95_over_median: 1.045
          change_pct: 0.534
          ci95_low_pct: -0.977
          ci95_high_pct: 2.839
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 18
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
    change_pct: -1.024
    reason: "The registered metadata fingerprint was stable, while 26 of 280 timed samples exceeded the quiet-host CPU budget. All seven jobs were run in the original schedule. The retained pairs do not establish ordinary-scan noninferiority."
    commit: null
    kept: neither
---
# macOS empty token sink blocked by CPU pressure on the stable corpus

The third attempt reran the seven registered jobs on the same 1,533-entry corpus with
the same release binaries.
The oracle verified that the reference tree and candidate outputs stayed stable
throughout the schedule.

## Verdict

**BLOCKED** — The registered metadata fingerprint was stable, while 26 of 280 timed
samples exceeded the quiet-host CPU budget.
All seven jobs were run in the original schedule.
The retained pairs do not establish ordinary-scan noninferiority.
