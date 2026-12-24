---
title: "Linux: Tier 1 content analysis against v0.8.0 on the kernel tree"
softschema:
  contract: fdu.performance:Experiment/v1
  schema: experiment.schema.yaml
  envelope: experiment
  status: enforced
experiment:
  id: exp-251
  title: "Linux: Tier 1 content analysis against v0.8.0 on the kernel tree"
  date: "2026-12-24"
  hypotheses:
    - H206
    - H207
    - H208
    - H214
    - H215
  subject:
    tree_label: linux-v6.12
    tree_root_id: 97f1ea6dfda71163d4917ac9775922a4367cffd9d532f95b8b6d68e7e7f3cb1e
    tree_engine_digest: fad4fe062023423f361c80d7e50560805c5b993619019133b1aa6c817b3e808e
    tree_provenance: "Shallow clone of github.com/torvalds/linux tag v6.12 at adc218676eef25575469234709c2d87185ca223a. Reconstructible: git clone --depth 1 --branch v6.12 https://github.com/torvalds/linux.git. Shape is the published v6.12 source tree plus the clone's .git directory as git left it; no extra workspace install. 92,474 entries and 358 .gitignore files, matching index-suite tree K."
    tree_reconstructible: true
    tree_entries: 92474
    tree_directories: 5769
    tree_files: 86643
    tree_symlinks: 62
    tree_apparent_bytes: 1759329559
    tree_allocated_bytes: 1965514752
    tree_max_depth: 14
    tree_mutated_during_run: false
    host_cpu: "Intel(R) Xeon(R) Processor @ 2.30GHz"
    host_arch: x86_64
    host_cores: 4
    host_performance_cores: 0
    host_efficiency_cores: 0
    host_memory_bytes: 16868503552
    host_system: Linux 6.18.44-fc-v5705
    filesystem: ext4
    host_virtualization: virtualized
    os_cache: warm-steady
  method:
    trials: 20
    warmups: 3
    interleaved: true
    control: "v0.8.0 engine (Block 0, 0ea0f9518)"
    candidate: Tier 1 stack and its Linux fixes (3f3bb646)
    control_binary:
      name: control
      sha256: 7924000151a4cf6bcc279aad0b4b557bff64f2b8927ab15aae3e89c1e5f3f289
      size_bytes: 5087568
      args: []
    candidate_binary:
      name: candidate
      sha256: 160f2dd09eb18201cd9fb60b94cbd32e4c490b97a75e20ff019c1ea45174cefe
      size_bytes: 5210376
      args: []
    toolchain: rustc 1.100.0 (0ef1bc386 2026-11-09)
    build_profile: release
    campaign_stage: discovery
    confidence_interval: paired-bootstrap-median-95-v1
    stopping_rule: fixed-N-no-optional-stopping-v1
    run_artifact: docs/project/experiments/evidence/exp-251/run.json.gz
  results:
    - job: all-units-cache-hit
      start_state: warm
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 484396310.0
          candidate_median: 286849163.5
          control_p95_over_median: 1.297
          candidate_p95_over_median: 1.379
          change_pct: -40.162
          ci95_low_pct: -41.492
          ci95_high_pct: -40.056
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        component_ns:
          control_median: 381428352.5
          candidate_median: 206478545.5
          control_p95_over_median: 1.387
          candidate_p95_over_median: 1.328
          change_pct: -46.061
          ci95_low_pct: -48.174
          ci95_high_pct: -45.295
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        cpu_ns:
          control_median: 483727500.0
          candidate_median: 285770500.0
          control_p95_over_median: 1.298
          candidate_p95_over_median: 1.381
          change_pct: -40.221
          ci95_low_pct: -41.529
          ci95_high_pct: -40.139
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        user_cpu_ns:
          control_median: 448428500.0
          candidate_median: 257049500.0
          control_p95_over_median: 1.302
          candidate_p95_over_median: 1.348
          change_pct: -42.387
          ci95_low_pct: -44.525
          ci95_high_pct: -40.816
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        system_cpu_ns:
          control_median: 36055500.0
          candidate_median: 32117000.0
          control_p95_over_median: 1.336
          candidate_p95_over_median: 1.857
          change_pct: -12.197
          ci95_low_pct: -22.191
          ci95_high_pct: -2.2
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        blocked_ns:
          control_median: 764582.5
          candidate_median: 628826.5
          control_p95_over_median: 2.328
          candidate_p95_over_median: 2.963
          change_pct: -16.508
          ci95_low_pct: -37.27
          ci95_high_pct: 26.254
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 20
        peak_rss_bytes:
          control_median: 123602944.0
          candidate_median: 87621632.0
          control_p95_over_median: 1.002
          candidate_p95_over_median: 1.001
          change_pct: -29.078
          ci95_low_pct: -29.151
          ci95_high_pct: -29.015
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
      qualification:
        campaign_stage: discovery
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
    - job: code-sloc
      start_state: cold
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 5885728505.5
          candidate_median: 4650860656.0
          control_p95_over_median: 1.241
          candidate_p95_over_median: 1.169
          change_pct: -22.11
          ci95_low_pct: -24.634
          ci95_high_pct: -19.146
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        component_ns:
          control_median: 5721971182.5
          candidate_median: 4495646604.5
          control_p95_over_median: 1.247
          candidate_p95_over_median: 1.174
          change_pct: -22.473
          ci95_low_pct: -24.973
          ci95_high_pct: -19.536
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        cpu_ns:
          control_median: 22019854500.0
          candidate_median: 16967206500.0
          control_p95_over_median: 1.258
          candidate_p95_over_median: 1.183
          change_pct: -23.673
          ci95_low_pct: -26.711
          ci95_high_pct: -21.054
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        user_cpu_ns:
          control_median: 20391349500.0
          candidate_median: 15348400500.0
          control_p95_over_median: 1.265
          candidate_p95_over_median: 1.195
          change_pct: -25.438
          ci95_low_pct: -28.531
          ci95_high_pct: -22.47
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        system_cpu_ns:
          control_median: 1763839000.0
          candidate_median: 1678356000.0
          control_p95_over_median: 1.115
          candidate_p95_over_median: 1.125
          change_pct: -4.925
          ci95_low_pct: -7.458
          ci95_high_pct: 1.041
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 20
        peak_rss_bytes:
          control_median: 92712960.0
          candidate_median: 82583552.0
          control_p95_over_median: 1.021
          candidate_p95_over_median: 1.02
          change_pct: -11.072
          ci95_low_pct: -12.063
          ci95_high_pct: -10.35
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
      qualification:
        campaign_stage: discovery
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
          control_median: 440739958.5
          candidate_median: 256608858.5
          control_p95_over_median: 1.018
          candidate_p95_over_median: 1.034
          change_pct: -41.953
          ci95_low_pct: -42.07
          ci95_high_pct: -41.335
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        component_ns:
          control_median: 343584711.5
          candidate_median: 177190592.0
          control_p95_over_median: 1.016
          candidate_p95_over_median: 1.05
          change_pct: -48.526
          ci95_low_pct: -48.893
          ci95_high_pct: -47.813
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        cpu_ns:
          control_median: 440147500.0
          candidate_median: 256204000.0
          control_p95_over_median: 1.019
          candidate_p95_over_median: 1.034
          change_pct: -41.994
          ci95_low_pct: -42.131
          ci95_high_pct: -41.382
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        user_cpu_ns:
          control_median: 410862000.0
          candidate_median: 231816500.0
          control_p95_over_median: 1.037
          candidate_p95_over_median: 1.044
          change_pct: -43.782
          ci95_low_pct: -45.532
          ci95_high_pct: -42.955
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        system_cpu_ns:
          control_median: 31964500.0
          candidate_median: 27834000.0
          control_p95_over_median: 1.747
          candidate_p95_over_median: 1.295
          change_pct: -11.329
          ci95_low_pct: -22.795
          ci95_high_pct: 6.396
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 20
        blocked_ns:
          control_median: 460755.0
          candidate_median: 465040.5
          control_p95_over_median: 1.481
          candidate_p95_over_median: 1.439
          change_pct: 1.077
          ci95_low_pct: -22.365
          ci95_high_pct: 7.519
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 20
        peak_rss_bytes:
          control_median: 123539456.0
          candidate_median: 87681024.0
          control_p95_over_median: 1.001
          candidate_p95_over_median: 1.001
          change_pct: -29.019
          ci95_low_pct: -29.055
          ci95_high_pct: -28.971
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
      qualification:
        campaign_stage: discovery
        classification: inconclusive
        confirmable: false
        major_fault_delta_limit: 0.0
        noninferiority_margin_pct: 3.0
        reasons:
          - "involuntary_context_switches straddles its +50% regression limit"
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
          control_median: 823048000.5
          candidate_median: 452875087.0
          control_p95_over_median: 1.279
          candidate_p95_over_median: 1.19
          change_pct: -45.517
          ci95_low_pct: -47.46
          ci95_high_pct: -44.526
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        component_ns:
          control_median: 725740884.5
          candidate_median: 372135278.5
          control_p95_over_median: 1.311
          candidate_p95_over_median: 1.232
          change_pct: -49.115
          ci95_low_pct: -51.345
          ci95_high_pct: -48.038
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        cpu_ns:
          control_median: 819213500.0
          candidate_median: 452318000.0
          control_p95_over_median: 1.284
          candidate_p95_over_median: 1.19
          change_pct: -45.624
          ci95_low_pct: -47.145
          ci95_high_pct: -44.551
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        user_cpu_ns:
          control_median: 780624500.0
          candidate_median: 414387000.0
          control_p95_over_median: 1.261
          candidate_p95_over_median: 1.202
          change_pct: -47.349
          ci95_low_pct: -49.736
          ci95_high_pct: -46.359
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        system_cpu_ns:
          control_median: 43995500.0
          candidate_median: 43951000.0
          control_p95_over_median: 1.545
          candidate_p95_over_median: 1.455
          change_pct: -0.083
          ci95_low_pct: -17.941
          ci95_high_pct: 8.997
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 20
        blocked_ns:
          control_median: 724036.0
          candidate_median: 643197.5
          control_p95_over_median: 3.316
          candidate_p95_over_median: 2.199
          change_pct: -16.846
          ci95_low_pct: -46.182
          ci95_high_pct: 6.084
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 20
        peak_rss_bytes:
          control_median: 129179648.0
          candidate_median: 96403456.0
          control_p95_over_median: 1.002
          candidate_p95_over_median: 1.002
          change_pct: -25.381
          ci95_low_pct: -25.417
          ci95_high_pct: -25.345
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
      qualification:
        campaign_stage: discovery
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
          control_median: 2402365630.0
          candidate_median: 1678516116.5
          control_p95_over_median: 1.21
          candidate_p95_over_median: 1.084
          change_pct: -30.484
          ci95_low_pct: -32.956
          ci95_high_pct: -27.427
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        component_ns:
          control_median: 2247631555.5
          candidate_median: 1529503558.5
          control_p95_over_median: 1.219
          candidate_p95_over_median: 1.093
          change_pct: -31.931
          ci95_low_pct: -34.867
          ci95_high_pct: -29.016
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        cpu_ns:
          control_median: 8039091500.0
          candidate_median: 4818833000.0
          control_p95_over_median: 1.236
          candidate_p95_over_median: 1.086
          change_pct: -39.873
          ci95_low_pct: -41.957
          ci95_high_pct: -38.097
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        user_cpu_ns:
          control_median: 6640926500.0
          candidate_median: 3544989000.0
          control_p95_over_median: 1.257
          candidate_p95_over_median: 1.072
          change_pct: -47.329
          ci95_low_pct: -49.381
          ci95_high_pct: -46.416
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        system_cpu_ns:
          control_median: 1382157000.0
          candidate_median: 1307231000.0
          control_p95_over_median: 1.086
          candidate_p95_over_median: 1.082
          change_pct: -3.941
          ci95_low_pct: -9.624
          ci95_high_pct: -0.37
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        peak_rss_bytes:
          control_median: 91496448.0
          candidate_median: 82524160.0
          control_p95_over_median: 1.024
          candidate_p95_over_median: 1.027
          change_pct: -10.868
          ci95_low_pct: -11.626
          ci95_high_pct: -9.595
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
      qualification:
        campaign_stage: discovery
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
    - job: document-cache-hit
      start_state: warm
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 447554968.0
          candidate_median: 262215738.0
          control_p95_over_median: 1.008
          candidate_p95_over_median: 1.05
          change_pct: -41.656
          ci95_low_pct: -42.528
          ci95_high_pct: -40.582
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        component_ns:
          control_median: 349495573.0
          candidate_median: 182069043.5
          control_p95_over_median: 1.012
          candidate_p95_over_median: 1.073
          change_pct: -48.225
          ci95_low_pct: -49.077
          ci95_high_pct: -47.072
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        cpu_ns:
          control_median: 447040500.0
          candidate_median: 261559000.0
          control_p95_over_median: 1.008
          candidate_p95_over_median: 1.051
          change_pct: -41.703
          ci95_low_pct: -42.568
          ci95_high_pct: -40.686
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        user_cpu_ns:
          control_median: 407386000.0
          candidate_median: 227860500.0
          control_p95_over_median: 1.061
          candidate_p95_over_median: 1.068
          change_pct: -44.675
          ci95_low_pct: -46.37
          ci95_high_pct: -42.329
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        system_cpu_ns:
          control_median: 36133000.0
          candidate_median: 36269000.0
          control_p95_over_median: 1.435
          candidate_p95_over_median: 1.206
          change_pct: -11.39
          ci95_low_pct: -19.196
          ci95_high_pct: 10.434
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 20
        blocked_ns:
          control_median: 537169.5
          candidate_median: 515710.0
          control_p95_over_median: 1.605
          candidate_p95_over_median: 1.7
          change_pct: 5.042
          ci95_low_pct: -18.23
          ci95_high_pct: 31.564
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 20
        peak_rss_bytes:
          control_median: 123621376.0
          candidate_median: 79304704.0
          control_p95_over_median: 1.002
          candidate_p95_over_median: 1.001
          change_pct: -35.857
          ci95_low_pct: -35.912
          ci95_high_pct: -35.808
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
      qualification:
        campaign_stage: discovery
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
          control_median: 2531205801.0
          candidate_median: 1635046978.0
          control_p95_over_median: 1.197
          candidate_p95_over_median: 1.085
          change_pct: -35.524
          ci95_low_pct: -37.272
          ci95_high_pct: -34.733
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        component_ns:
          control_median: 2380569497.5
          candidate_median: 1497023733.0
          control_p95_over_median: 1.207
          candidate_p95_over_median: 1.082
          change_pct: -37.319
          ci95_low_pct: -39.037
          ci95_high_pct: -36.612
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        cpu_ns:
          control_median: 8591541000.0
          candidate_median: 4607246500.0
          control_p95_over_median: 1.242
          candidate_p95_over_median: 1.124
          change_pct: -46.306
          ci95_low_pct: -47.429
          ci95_high_pct: -45.759
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        user_cpu_ns:
          control_median: 7274106500.0
          candidate_median: 3353110500.0
          control_p95_over_median: 1.284
          candidate_p95_over_median: 1.122
          change_pct: -54.177
          ci95_low_pct: -55.199
          ci95_high_pct: -53.001
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        system_cpu_ns:
          control_median: 1386549000.0
          candidate_median: 1264076000.0
          control_p95_over_median: 1.061
          candidate_p95_over_median: 1.119
          change_pct: -7.639
          ci95_low_pct: -10.845
          ci95_high_pct: -3.232
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        peak_rss_bytes:
          control_median: 92567552.0
          candidate_median: 83318784.0
          control_p95_over_median: 1.017
          candidate_p95_over_median: 1.021
          change_pct: -10.275
          ci95_low_pct: -11.952
          ci95_high_pct: -9.723
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
      qualification:
        campaign_stage: discovery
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
          control_median: 2533447966.0
          candidate_median: 1624270962.0
          control_p95_over_median: 1.164
          candidate_p95_over_median: 1.039
          change_pct: -36.252
          ci95_low_pct: -37.257
          ci95_high_pct: -35.406
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        component_ns:
          control_median: 2380483688.5
          candidate_median: 1484025589.0
          control_p95_over_median: 1.176
          candidate_p95_over_median: 1.043
          change_pct: -38.134
          ci95_low_pct: -39.066
          ci95_high_pct: -37.11
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        cpu_ns:
          control_median: 8660692000.0
          candidate_median: 4628103000.0
          control_p95_over_median: 1.182
          candidate_p95_over_median: 1.054
          change_pct: -46.584
          ci95_low_pct: -47.519
          ci95_high_pct: -45.782
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        user_cpu_ns:
          control_median: 7327166000.0
          candidate_median: 3390784000.0
          control_p95_over_median: 1.2
          candidate_p95_over_median: 1.056
          change_pct: -53.88
          ci95_low_pct: -54.356
          ci95_high_pct: -52.751
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        system_cpu_ns:
          control_median: 1398105500.0
          candidate_median: 1248144000.0
          control_p95_over_median: 1.053
          candidate_p95_over_median: 1.127
          change_pct: -10.392
          ci95_low_pct: -13.055
          ci95_high_pct: -5.277
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        peak_rss_bytes:
          control_median: 92719104.0
          candidate_median: 82663424.0
          control_p95_over_median: 1.016
          candidate_p95_over_median: 1.03
          change_pct: -10.867
          ci95_low_pct: -11.72
          ci95_high_pct: -9.816
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
      qualification:
        campaign_stage: discovery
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
    primary_job: code-sloc
    primary_metric: wall_ns
    change_pct: -22.11
    reason: "Every cold and warm content job is faster, uses less CPU and peaks lower"
    commit: 3f3bb646
    kept: candidate
---
## Context

Cold analysis gains from the reused scratch, the bulk scans and the smaller retained
state; the cache-hit jobs gain from the bulk sidecar load.
The alternating-units job, which `fdu-j5jh` asks about, gains the most.

Measured on a quiet 4-CPU x86_64 Linux VM (ext4, warm page cache): 20 timed trials for
each variant after 3 discarded warmups, interleaved, with no invalid sample.
The control is the v0.8.0 engine behind the current probe; the candidate is everything
since. These numbers are not comparable with the uncontrolled macOS runs of the same
jobs.

It includes the heredoc check asked once per piece (`e1a7d101`).

## Results

Medians, v0.8.0 → candidate, then the paired median change and its 95% interval.

| Job | Wall | Component | CPU | Peak RSS |
| --- | --- | --- | --- | --- |
| `content-basic` | 2402.4 → 1678.5 ms, −30.48% [−32.96%, −27.43%] | 2247.6 → 1529.5 ms, −31.93% [−34.87%, −29.02%] | 8039.1 → 4818.8 ms, −39.87% [−41.96%, −38.10%] | 87.3 → 78.7 MiB, −10.87% [−11.63%, −9.60%] |
| `code-sloc` | 5885.7 → 4650.9 ms, −22.11% [−24.63%, −19.15%] | 5722.0 → 4495.6 ms, −22.47% [−24.97%, −19.54%] | 22019.9 → 16967.2 ms, −23.67% [−26.71%, −21.05%] | 88.4 → 78.8 MiB, −11.07% [−12.06%, −10.35%] |
| `markdown-prose` | 2531.2 → 1635.0 ms, −35.52% [−37.27%, −34.73%] | 2380.6 → 1497.0 ms, −37.32% [−39.04%, −36.61%] | 8591.5 → 4607.2 ms, −46.31% [−47.43%, −45.76%] | 88.3 → 79.5 MiB, −10.28% [−11.95%, −9.72%] |
| `text-prose` | 2533.4 → 1624.3 ms, −36.25% [−37.26%, −35.41%] | 2380.5 → 1484.0 ms, −38.13% [−39.07%, −37.11%] | 8660.7 → 4628.1 ms, −46.58% [−47.52%, −45.78%] | 88.4 → 78.8 MiB, −10.87% [−11.72%, −9.82%] |
| `code-sloc-cache-hit` | 440.7 → 256.6 ms, −41.95% [−42.07%, −41.34%] | 343.6 → 177.2 ms, −48.53% [−48.89%, −47.81%] | 440.1 → 256.2 ms, −41.99% [−42.13%, −41.38%] | 117.8 → 83.6 MiB, −29.02% [−29.05%, −28.97%] |
| `document-cache-hit` | 447.6 → 262.2 ms, −41.66% [−42.53%, −40.58%] | 349.5 → 182.1 ms, −48.23% [−49.08%, −47.07%] | 447.0 → 261.6 ms, −41.70% [−42.57%, −40.69%] | 117.9 → 75.6 MiB, −35.86% [−35.91%, −35.81%] |
| `all-units-cache-hit` | 484.4 → 286.8 ms, −40.16% [−41.49%, −40.06%] | 381.4 → 206.5 ms, −46.06% [−48.17%, −45.30%] | 483.7 → 285.8 ms, −40.22% [−41.53%, −40.14%] | 117.9 → 83.6 MiB, −29.08% [−29.15%, −29.02%] |
| `content-alternating-units` | 823.0 → 452.9 ms, −45.52% [−47.46%, −44.53%] | 725.7 → 372.1 ms, −49.12% [−51.34%, −48.04%] | 819.2 → 452.3 ms, −45.62% [−47.15%, −44.55%] | 123.2 → 91.9 MiB, −25.38% [−25.42%, −25.34%] |
