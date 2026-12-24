---
title: "Linux: Tier 1 against v0.8.0 on a directory-dense npm tree"
softschema:
  contract: fdu.performance:Experiment/v1
  schema: experiment.schema.yaml
  envelope: experiment
  status: enforced
experiment:
  id: exp-255
  title: "Linux: Tier 1 against v0.8.0 on a directory-dense npm tree"
  date: "2026-12-24"
  hypotheses:
    - H205
    - H212
    - H216
    - H217
    - H218
  subject:
    tree_label: node-modules-dense
    tree_root_id: ab73940762a9d3926b55806b0be968045c054b971a08b7bf261b9cd899647b72
    tree_engine_digest: 6256cfc00e74b284d638ff4185f412586c4a1975cc19937706b535e9df32f0a1
    tree_provenance: "A frozen npm dependency tree: npm install of 16 pinned top-level packages (@angular/cli 18.2.12, @nestjs/cli 10.4.8, next 14.2.18, gatsby 5.13.7, @storybook/react 8.4.5, webpack 5.96.1, react-scripts 5.0.1, aws-sdk 2.1692.0, date-fns 4.1.0, @mui/icons-material 6.1.8, lodash 4.17.21, rxjs 7.8.1, core-js 3.39.0, typescript 5.6.3, @fluentui/react 8.122.1, antd 5.22.2), kept as node_modules plus its package-lock.json (sha256 e08bbd3cd6ce5b8b24456fba50dd205a0572cff75feeee0ae3a8a56592d73f61). Transitive versions depend on the registry at install time, so only the same lockfile reproduces the tree. The Tier 2 directory-dense subject."
    tree_reconstructible: false
    tree_entries: 160677
    tree_directories: 13586
    tree_files: 146963
    tree_symlinks: 128
    tree_apparent_bytes: 998297461
    tree_allocated_bytes: 1467613184
    tree_max_depth: 12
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
    run_artifact: docs/project/experiments/evidence/exp-255/run.json.gz
  results:
    - job: aggregate-summary
      start_state: cold
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 93236281.0
          candidate_median: 91960442.5
          control_p95_over_median: 1.049
          candidate_p95_over_median: 1.072
          change_pct: -0.314
          ci95_low_pct: -3.019
          ci95_high_pct: 3.382
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 20
        component_ns:
          control_median: 91258412.0
          candidate_median: 89800336.0
          control_p95_over_median: 1.049
          candidate_p95_over_median: 1.077
          change_pct: -0.459
          ci95_low_pct: -3.076
          ci95_high_pct: 3.335
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 20
        cpu_ns:
          control_median: 289369000.0
          candidate_median: 289806500.0
          control_p95_over_median: 1.07
          candidate_p95_over_median: 1.098
          change_pct: -0.04
          ci95_low_pct: -2.442
          ci95_high_pct: 1.757
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 20
        user_cpu_ns:
          control_median: 50399500.0
          candidate_median: 48537500.0
          control_p95_over_median: 1.244
          candidate_p95_over_median: 1.468
          change_pct: -4.746
          ci95_low_pct: -22.912
          ci95_high_pct: 23.125
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 20
        system_cpu_ns:
          control_median: 240397000.0
          candidate_median: 243675000.0
          control_p95_over_median: 1.116
          candidate_p95_over_median: 1.137
          change_pct: 1.994
          ci95_low_pct: -4.407
          ci95_high_pct: 6.752
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 20
      qualification:
        campaign_stage: discovery
        classification: inconclusive
        confirmable: false
        major_fault_delta_limit: 0.0
        noninferiority_margin_pct: 3.0
        reasons:
          - peak_rss_bytes is missing a paired percent interval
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
    - job: cold-scan-index
      start_state: cold
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 253071073.5
          candidate_median: 243794765.5
          control_p95_over_median: 1.037
          candidate_p95_over_median: 1.047
          change_pct: -3.938
          ci95_low_pct: -4.694
          ci95_high_pct: -2.189
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        component_ns:
          control_median: 104913059.0
          candidate_median: 100005456.0
          control_p95_over_median: 1.072
          candidate_p95_over_median: 1.099
          change_pct: -4.232
          ci95_low_pct: -5.869
          ci95_high_pct: -1.95
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        cpu_ns:
          control_median: 478536000.0
          candidate_median: 463346500.0
          control_p95_over_median: 1.074
          candidate_p95_over_median: 1.099
          change_pct: -3.179
          ci95_low_pct: -4.597
          ci95_high_pct: 0.132
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 20
        user_cpu_ns:
          control_median: 231966000.0
          candidate_median: 218847500.0
          control_p95_over_median: 1.096
          candidate_p95_over_median: 1.101
          change_pct: -6.293
          ci95_low_pct: -9.997
          ci95_high_pct: 0.046
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 20
        system_cpu_ns:
          control_median: 244023500.0
          candidate_median: 252680500.0
          control_p95_over_median: 1.142
          candidate_p95_over_median: 1.14
          change_pct: 3.27
          ci95_low_pct: -4.912
          ci95_high_pct: 7.484
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 20
        peak_rss_bytes:
          control_median: 54824960.0
          candidate_median: 38637568.0
          control_p95_over_median: 1.015
          candidate_p95_over_median: 1.02
          change_pct: -29.682
          ci95_low_pct: -30.608
          ci95_high_pct: -28.81
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
      qualification:
        campaign_stage: discovery
        classification: inferior
        confirmable: false
        major_fault_delta_limit: 0.0
        noninferiority_margin_pct: 3.0
        reasons:
          - "voluntary_context_switches straddles its +50% regression limit"
          - "involuntary_context_switches exceeds its +50% regression limit"
        resource_limits_pct:
          cpu_ns: 50.0
          involuntary_context_switches: 50.0
          minor_faults: 10.0
          peak_rss_bytes: 5.0
          system_cpu_ns: 75.0
          voluntary_context_switches: 50.0
        resources:
          cpu_ns: within-limit
          involuntary_context_switches: rejected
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
          control_median: 96155101.5
          candidate_median: 95039340.5
          control_p95_over_median: 1.118
          candidate_p95_over_median: 1.197
          change_pct: -0.911
          ci95_low_pct: -2.493
          ci95_high_pct: 3.026
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 20
        component_ns:
          control_median: 93850629.0
          candidate_median: 92900106.0
          control_p95_over_median: 1.12
          candidate_p95_over_median: 1.196
          change_pct: -0.608
          ci95_low_pct: -2.761
          ci95_high_pct: 3.313
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 20
        cpu_ns:
          control_median: 302544500.0
          candidate_median: 296908000.0
          control_p95_over_median: 1.107
          candidate_p95_over_median: 1.106
          change_pct: -1.218
          ci95_low_pct: -2.365
          ci95_high_pct: 0.008
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 20
        user_cpu_ns:
          control_median: 63764000.0
          candidate_median: 71719000.0
          control_p95_over_median: 1.458
          candidate_p95_over_median: 1.245
          change_pct: 8.628
          ci95_low_pct: -3.964
          ci95_high_pct: 23.547
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 20
        system_cpu_ns:
          control_median: 236227500.0
          candidate_median: 230179000.0
          control_p95_over_median: 1.163
          candidate_p95_over_median: 1.125
          change_pct: -3.024
          ci95_low_pct: -5.919
          ci95_high_pct: -0.121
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
          - peak_rss_bytes is missing a paired percent interval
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
    - job: warm-revalidate
      start_state: warm
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 386604254.0
          candidate_median: 306742111.0
          control_p95_over_median: 1.024
          candidate_p95_over_median: 1.023
          change_pct: -21.094
          ci95_low_pct: -21.947
          ci95_high_pct: -19.4
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        component_ns:
          control_median: 133218529.5
          candidate_median: 131437594.5
          control_p95_over_median: 1.049
          candidate_p95_over_median: 1.066
          change_pct: -1.29
          ci95_low_pct: -4.706
          ci95_high_pct: 2.582
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 20
        cpu_ns:
          control_median: 596506500.0
          candidate_median: 525671500.0
          control_p95_over_median: 1.023
          candidate_p95_over_median: 1.033
          change_pct: -11.858
          ci95_low_pct: -12.186
          ci95_high_pct: -11.18
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        user_cpu_ns:
          control_median: 348311500.0
          candidate_median: 285009000.0
          control_p95_over_median: 1.071
          candidate_p95_over_median: 1.107
          change_pct: -18.762
          ci95_low_pct: -21.028
          ci95_high_pct: -11.432
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        system_cpu_ns:
          control_median: 247370500.0
          candidate_median: 241819500.0
          control_p95_over_median: 1.11
          candidate_p95_over_median: 1.114
          change_pct: -2.789
          ci95_low_pct: -13.15
          ci95_high_pct: 6.597
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 20
        peak_rss_bytes:
          control_median: 76038144.0
          candidate_median: 42795008.0
          control_p95_over_median: 1.062
          candidate_p95_over_median: 1.027
          change_pct: -43.899
          ci95_low_pct: -44.265
          ci95_high_pct: -43.134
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
    - job: warm-snapshot-load
      start_state: warm
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 249401322.0
          candidate_median: 171984415.5
          control_p95_over_median: 1.015
          candidate_p95_over_median: 1.014
          change_pct: -30.94
          ci95_low_pct: -31.296
          ci95_high_pct: -30.784
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        component_ns:
          control_median: 90995018.5
          candidate_median: 32706462.5
          control_p95_over_median: 1.016
          candidate_p95_over_median: 1.027
          change_pct: -64.082
          ci95_low_pct: -64.256
          ci95_high_pct: -63.902
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        cpu_ns:
          control_median: 249029500.0
          candidate_median: 171514500.0
          control_p95_over_median: 1.013
          candidate_p95_over_median: 1.013
          change_pct: -30.984
          ci95_low_pct: -31.352
          ci95_high_pct: -30.873
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        user_cpu_ns:
          control_median: 233213500.0
          candidate_median: 163069000.0
          control_p95_over_median: 1.048
          candidate_p95_over_median: 1.057
          change_pct: -28.845
          ci95_low_pct: -30.832
          ci95_high_pct: -27.699
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        system_cpu_ns:
          control_median: 14099000.0
          candidate_median: 7977000.0
          control_p95_over_median: 1.987
          candidate_p95_over_median: 1.993
          change_pct: -59.058
          ci95_low_pct: -70.806
          ci95_high_pct: -22.054
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        blocked_ns:
          control_median: 406355.0
          candidate_median: 406326.5
          control_p95_over_median: 1.816
          candidate_p95_over_median: 1.501
          change_pct: -9.859
          ci95_low_pct: -21.24
          ci95_high_pct: 11.062
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 20
      qualification:
        campaign_stage: discovery
        classification: inconclusive
        confirmable: false
        major_fault_delta_limit: 0.0
        noninferiority_margin_pct: 3.0
        reasons:
          - peak_rss_bytes is missing a paired percent interval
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
  reference_tools: []
  complexity:
    lines_changed: 0
    new_dependencies: []
    new_unsafe_blocks: 0
    new_failure_modes: []
    notes: ""
  verdict:
    decision: accepted
    primary_job: warm-snapshot-load
    primary_metric: wall_ns
    change_pct: -30.94
    reason: "A warm load takes 0.69x of v0.8.0's wall time and a warm revalidate 0.79x with 44% less peak memory; the default tree and summary are level"
    commit: 3f3bb646
    kept: candidate
---
## Context

A second deciding tree of a different character, 160,677 entries in 13,586 directories,
confirms the direction of the kernel results with smaller effects.

Measured on a quiet 4-CPU x86_64 Linux VM (ext4, warm page cache): 20 timed trials for
each variant after 3 discarded warmups, interleaved, with no invalid sample.
The control is the v0.8.0 engine behind the current probe; the candidate is everything
since. These numbers are not comparable with the uncontrolled macOS runs of the same
jobs.

## Results

Medians, v0.8.0 → candidate, then the paired median change and its 95% interval.

| Job | Wall | Component | CPU | Peak RSS |
| --- | --- | --- | --- | --- |
| `default-tree` | 96.2 → 95.0 ms, −0.91% [−2.49%, +3.03%] | 93.9 → 92.9 ms, −0.61% [−2.76%, +3.31%] | 302.5 → 296.9 ms, −1.22% [−2.37%, +0.01%] | – |
| `aggregate-summary` | 93.2 → 92.0 ms, −0.31% [−3.02%, +3.38%] | 91.3 → 89.8 ms, −0.46% [−3.08%, +3.33%] | 289.4 → 289.8 ms, −0.04% [−2.44%, +1.76%] | – |
| `cold-scan-index` | 253.1 → 243.8 ms, −3.94% [−4.69%, −2.19%] | 104.9 → 100.0 ms, −4.23% [−5.87%, −1.95%] | 478.5 → 463.3 ms, −3.18% [−4.60%, +0.13%] | 52.3 → 36.8 MiB, −29.68% [−30.61%, −28.81%] |
| `warm-snapshot-load` | 249.4 → 172.0 ms, −30.94% [−31.30%, −30.78%] | 91.0 → 32.7 ms, −64.08% [−64.26%, −63.90%] | 249.0 → 171.5 ms, −30.98% [−31.35%, −30.87%] | – |
| `warm-revalidate` | 386.6 → 306.7 ms, −21.09% [−21.95%, −19.40%] | 133.2 → 131.4 ms, −1.29% [−4.71%, +2.58%] | 596.5 → 525.7 ms, −11.86% [−12.19%, −11.18%] | 72.5 → 40.8 MiB, −43.90% [−44.27%, −43.13%] |
