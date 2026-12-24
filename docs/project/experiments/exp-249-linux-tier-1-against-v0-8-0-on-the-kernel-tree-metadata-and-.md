---
title: "Linux: Tier 1 against v0.8.0 on the kernel tree, metadata and snapshots"
softschema:
  contract: fdu.performance:Experiment/v1
  schema: experiment.schema.yaml
  envelope: experiment
  status: enforced
experiment:
  id: exp-249
  title: "Linux: Tier 1 against v0.8.0 on the kernel tree, metadata and snapshots"
  date: "2026-12-24"
  hypotheses:
    - H205
    - H212
    - H213
    - H216
    - H217
    - H218
    - H220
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
    run_artifact: docs/project/experiments/evidence/exp-249/run.json.gz
  results:
    - job: aggregate-summary
      start_state: cold
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 57455338.0
          candidate_median: 59906955.0
          control_p95_over_median: 1.112
          candidate_p95_over_median: 1.089
          change_pct: 0.857
          ci95_low_pct: -4.851
          ci95_high_pct: 8.12
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 20
        component_ns:
          control_median: 55070055.0
          candidate_median: 57135016.5
          control_p95_over_median: 1.115
          candidate_p95_over_median: 1.092
          change_pct: 0.536
          ci95_low_pct: -4.287
          ci95_high_pct: 8.115
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 20
        cpu_ns:
          control_median: 212878000.0
          candidate_median: 221572500.0
          control_p95_over_median: 1.113
          candidate_p95_over_median: 1.074
          change_pct: 0.004
          ci95_low_pct: -4.089
          ci95_high_pct: 5.905
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 20
        user_cpu_ns:
          control_median: 53995500.0
          candidate_median: 47593000.0
          control_p95_over_median: 1.288
          candidate_p95_over_median: 1.583
          change_pct: 13.494
          ci95_low_pct: -25.184
          ci95_high_pct: 40.429
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 20
        system_cpu_ns:
          control_median: 164108500.0
          candidate_median: 163844500.0
          control_p95_over_median: 1.097
          candidate_p95_over_median: 1.133
          change_pct: 0.934
          ci95_low_pct: -2.849
          ci95_high_pct: 8.047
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
    - job: cold-scan-index
      start_state: cold
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 153735922.5
          candidate_median: 146706785.0
          control_p95_over_median: 1.229
          candidate_p95_over_median: 1.291
          change_pct: -4.929
          ci95_low_pct: -9.692
          ci95_high_pct: 0.064
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 20
        component_ns:
          control_median: 70586302.0
          candidate_median: 65185251.5
          control_p95_over_median: 1.142
          candidate_p95_over_median: 1.089
          change_pct: -8.59
          ci95_low_pct: -9.839
          ci95_high_pct: -6.783
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        cpu_ns:
          control_median: 332710000.0
          candidate_median: 314887500.0
          control_p95_over_median: 1.154
          candidate_p95_over_median: 1.153
          change_pct: -5.631
          ci95_low_pct: -7.47
          ci95_high_pct: -3.041
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        user_cpu_ns:
          control_median: 159890000.0
          candidate_median: 145338500.0
          control_p95_over_median: 1.292
          candidate_p95_over_median: 1.213
          change_pct: -9.107
          ci95_low_pct: -19.984
          ci95_high_pct: 0.255
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 20
        system_cpu_ns:
          control_median: 174097000.0
          candidate_median: 177074000.0
          control_p95_over_median: 1.111
          candidate_p95_over_median: 1.123
          change_pct: 2.664
          ci95_low_pct: -0.634
          ci95_high_pct: 8.096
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
    - job: cold-snapshot-save
      start_state: cold
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 178269017.0
          candidate_median: 163972141.0
          control_p95_over_median: 1.169
          candidate_p95_over_median: 1.22
          change_pct: -9.049
          ci95_low_pct: -12.487
          ci95_high_pct: -3.596
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        component_ns:
          control_median: 19487790.0
          candidate_median: 13829674.0
          control_p95_over_median: 1.251
          candidate_p95_over_median: 1.147
          change_pct: -28.104
          ci95_low_pct: -31.58
          ci95_high_pct: -26.094
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        cpu_ns:
          control_median: 353123500.0
          candidate_median: 333375000.0
          control_p95_over_median: 1.128
          candidate_p95_over_median: 1.115
          change_pct: -6.94
          ci95_low_pct: -8.774
          ci95_high_pct: -3.85
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        user_cpu_ns:
          control_median: 180158500.0
          candidate_median: 157307500.0
          control_p95_over_median: 1.248
          candidate_p95_over_median: 1.257
          change_pct: -14.7
          ci95_low_pct: -21.436
          ci95_high_pct: -4.912
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        system_cpu_ns:
          control_median: 175810000.0
          candidate_median: 179823000.0
          control_p95_over_median: 1.214
          candidate_p95_over_median: 1.062
          change_pct: 1.414
          ci95_low_pct: -6.579
          ci95_high_pct: 6.797
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 20
        peak_rss_bytes:
          control_median: 40806400.0
          candidate_median: 30451712.0
          control_p95_over_median: 1.067
          candidate_p95_over_median: 1.093
          change_pct: -24.265
          ci95_low_pct: -26.709
          ci95_high_pct: -22.972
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
    - job: default-tree
      start_state: warm
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 59492178.5
          candidate_median: 60983977.5
          control_p95_over_median: 1.103
          candidate_p95_over_median: 1.056
          change_pct: 0.385
          ci95_low_pct: -3.593
          ci95_high_pct: 5.971
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 20
        component_ns:
          control_median: 57168597.5
          candidate_median: 58393685.5
          control_p95_over_median: 1.105
          candidate_p95_over_median: 1.054
          change_pct: 0.196
          ci95_low_pct: -3.919
          ci95_high_pct: 5.581
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 20
        cpu_ns:
          control_median: 215174500.0
          candidate_median: 219903000.0
          control_p95_over_median: 1.094
          candidate_p95_over_median: 1.074
          change_pct: 0.318
          ci95_low_pct: -4.703
          ci95_high_pct: 3.766
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 20
        user_cpu_ns:
          control_median: 49658500.0
          candidate_median: 57818000.0
          control_p95_over_median: 1.548
          candidate_p95_over_median: 1.278
          change_pct: 21.884
          ci95_low_pct: -6.153
          ci95_high_pct: 32.863
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 20
        system_cpu_ns:
          control_median: 162440000.0
          candidate_median: 160411500.0
          control_p95_over_median: 1.17
          candidate_p95_over_median: 1.174
          change_pct: -0.766
          ci95_low_pct: -5.726
          ci95_high_pct: 4.556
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
          peak_rss_bytes: inconclusive
          system_cpu_ns: within-limit
          voluntary_context_switches: within-limit
        policy_stable: null
        policy_rule: null
    - job: opened-discovery
      start_state: cold
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 1482371564.5
          candidate_median: 1242138468.0
          control_p95_over_median: 1.116
          candidate_p95_over_median: 1.063
          change_pct: -16.448
          ci95_low_pct: -18.531
          ci95_high_pct: -14.673
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        component_ns:
          control_median: 1124954605.5
          candidate_median: 912915965.0
          control_p95_over_median: 1.053
          candidate_p95_over_median: 1.048
          change_pct: -18.786
          ci95_low_pct: -19.799
          ci95_high_pct: -17.409
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        cpu_ns:
          control_median: 1556663500.0
          candidate_median: 1320540000.0
          control_p95_over_median: 1.112
          candidate_p95_over_median: 1.056
          change_pct: -15.797
          ci95_low_pct: -17.74
          ci95_high_pct: -13.984
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        user_cpu_ns:
          control_median: 1269234000.0
          candidate_median: 1032312500.0
          control_p95_over_median: 1.097
          candidate_p95_over_median: 1.053
          change_pct: -19.478
          ci95_low_pct: -20.318
          ci95_high_pct: -16.992
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        system_cpu_ns:
          control_median: 302252000.0
          candidate_median: 285162500.0
          control_p95_over_median: 1.166
          candidate_p95_over_median: 1.193
          change_pct: -4.072
          ci95_low_pct: -11.185
          ci95_high_pct: 1.04
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 20
        peak_rss_bytes:
          control_median: 112482304.0
          candidate_median: 85860352.0
          control_p95_over_median: 1.002
          candidate_p95_over_median: 1.002
          change_pct: -23.687
          ci95_low_pct: -23.726
          ci95_high_pct: -23.606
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
    - job: row-measures-type-mix
      start_state: cold
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 221995484.0
          candidate_median: 157347770.0
          control_p95_over_median: 1.124
          candidate_p95_over_median: 1.141
          change_pct: -28.706
          ci95_low_pct: -30.239
          ci95_high_pct: -26.479
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        component_ns:
          control_median: 71571448.5
          candidate_median: 16608531.5
          control_p95_over_median: 1.33
          candidate_p95_over_median: 1.361
          change_pct: -76.649
          ci95_low_pct: -77.332
          ci95_high_pct: -76.034
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        cpu_ns:
          control_median: 395546500.0
          candidate_median: 321180000.0
          control_p95_over_median: 1.064
          candidate_p95_over_median: 1.131
          change_pct: -17.887
          ci95_low_pct: -22.178
          ci95_high_pct: -15.342
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        user_cpu_ns:
          control_median: 220527000.0
          candidate_median: 154816000.0
          control_p95_over_median: 1.186
          candidate_p95_over_median: 1.203
          change_pct: -29.492
          ci95_low_pct: -33.288
          ci95_high_pct: -25.45
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        system_cpu_ns:
          control_median: 175311500.0
          candidate_median: 164562500.0
          control_p95_over_median: 1.107
          candidate_p95_over_median: 1.117
          change_pct: -4.301
          ci95_low_pct: -11.071
          ci95_high_pct: 0.304
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 20
      qualification:
        campaign_stage: discovery
        classification: inconclusive
        confirmable: false
        major_fault_delta_limit: 0.0
        noninferiority_margin_pct: 3.0
        reasons:
          - peak_rss_bytes is missing a paired percent interval
          - "voluntary_context_switches straddles its +50% regression limit"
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
    - job: warm-revalidate
      start_state: warm
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 396834685.5
          candidate_median: 203760172.5
          control_p95_over_median: 1.277
          candidate_p95_over_median: 1.191
          change_pct: -51.405
          ci95_low_pct: -53.199
          ci95_high_pct: -48.227
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        component_ns:
          control_median: 74482043.5
          candidate_median: 70293495.0
          control_p95_over_median: 1.074
          candidate_p95_over_median: 1.087
          change_pct: -1.671
          ci95_low_pct: -7.645
          ci95_high_pct: 0.891
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 20
        cpu_ns:
          control_median: 582643500.0
          candidate_median: 392203500.0
          control_p95_over_median: 1.187
          candidate_p95_over_median: 1.108
          change_pct: -34.171
          ci95_low_pct: -35.927
          ci95_high_pct: -30.262
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        user_cpu_ns:
          control_median: 395091500.0
          candidate_median: 208984500.0
          control_p95_over_median: 1.235
          candidate_p95_over_median: 1.191
          change_pct: -49.835
          ci95_low_pct: -51.92
          ci95_high_pct: -44.106
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        system_cpu_ns:
          control_median: 189511000.0
          candidate_median: 188652500.0
          control_p95_over_median: 1.184
          candidate_p95_over_median: 1.13
          change_pct: -2.704
          ci95_low_pct: -9.01
          ci95_high_pct: 7.149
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
    - job: warm-snapshot-load
      start_state: warm
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 334172135.5
          candidate_median: 124205528.5
          control_p95_over_median: 1.316
          candidate_p95_over_median: 1.324
          change_pct: -61.433
          ci95_low_pct: -63.232
          ci95_high_pct: -59.312
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        component_ns:
          control_median: 238511257.5
          candidate_median: 45146340.5
          control_p95_over_median: 1.309
          candidate_p95_over_median: 1.285
          change_pct: -80.893
          ci95_low_pct: -82.327
          ci95_high_pct: -80.178
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        cpu_ns:
          control_median: 333605000.0
          candidate_median: 123495000.0
          control_p95_over_median: 1.316
          candidate_p95_over_median: 1.328
          change_pct: -61.521
          ci95_low_pct: -63.345
          ci95_high_pct: -59.332
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        user_cpu_ns:
          control_median: 327585500.0
          candidate_median: 121517000.0
          control_p95_over_median: 1.31
          candidate_p95_over_median: 1.348
          change_pct: -61.681
          ci95_low_pct: -64.974
          ci95_high_pct: -58.765
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        system_cpu_ns:
          control_median: 11960000.0
          candidate_median: 4058500.0
          control_p95_over_median: 1.666
          candidate_p95_over_median: 2.953
          change_pct: -54.237
          ci95_low_pct: -74.579
          ci95_high_pct: -1.234
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        blocked_ns:
          control_median: 586675.0
          candidate_median: 532640.5
          control_p95_over_median: 3.163
          candidate_p95_over_median: 1.366
          change_pct: -0.899
          ci95_low_pct: -28.367
          ci95_high_pct: 12.712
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
    change_pct: -61.433
    reason: "A warm load takes 0.39x of v0.8.0's wall time and a warm revalidate 0.49x; the default tree and the summary, which v0.8.0 already folded without an index, are level"
    commit: 3f3bb646
    kept: candidate
---
## Context

The first quiet Linux comparison of the whole stack against v0.8.0. The plain tree and
summary views do not move; the gains are in the snapshot load, the opened root and the
row measures.

Measured on a quiet 4-CPU x86_64 Linux VM (ext4, warm page cache): 20 timed trials for
each variant after 3 discarded warmups, interleaved, with no invalid sample.
The control is the v0.8.0 engine behind the current probe; the candidate is everything
since. These numbers are not comparable with the uncontrolled macOS runs of the same
jobs.

It includes the `.gitignore` lookups by bytes (`59629d49`) and reclassification by
directory chain (`be1c0c15`), which the snapshot and revalidate jobs exercise.

## Results

Medians, v0.8.0 → candidate, then the paired median change and its 95% interval.

| Job | Wall | Component | CPU | Peak RSS |
| --- | --- | --- | --- | --- |
| `default-tree` | 59.5 → 61.0 ms, +0.39% [−3.59%, +5.97%] | 57.2 → 58.4 ms, +0.20% [−3.92%, +5.58%] | 215.2 → 219.9 ms, +0.32% [−4.70%, +3.77%] | – |
| `aggregate-summary` | 57.5 → 59.9 ms, +0.86% [−4.85%, +8.12%] | 55.1 → 57.1 ms, +0.54% [−4.29%, +8.12%] | 212.9 → 221.6 ms, +0.00% [−4.09%, +5.91%] | – |
| `cold-scan-index` | 153.7 → 146.7 ms, −4.93% [−9.69%, +0.06%] | 70.6 → 65.2 ms, −8.59% [−9.84%, −6.78%] | 332.7 → 314.9 ms, −5.63% [−7.47%, −3.04%] | – |
| `cold-snapshot-save` | 178.3 → 164.0 ms, −9.05% [−12.49%, −3.60%] | 19.5 → 13.8 ms, −28.10% [−31.58%, −26.09%] | 353.1 → 333.4 ms, −6.94% [−8.77%, −3.85%] | 38.9 → 29.0 MiB, −24.27% [−26.71%, −22.97%] |
| `warm-snapshot-load` | 334.2 → 124.2 ms, −61.43% [−63.23%, −59.31%] | 238.5 → 45.1 ms, −80.89% [−82.33%, −80.18%] | 333.6 → 123.5 ms, −61.52% [−63.34%, −59.33%] | – |
| `warm-revalidate` | 396.8 → 203.8 ms, −51.41% [−53.20%, −48.23%] | 74.5 → 70.3 ms, −1.67% [−7.64%, +0.89%] | 582.6 → 392.2 ms, −34.17% [−35.93%, −30.26%] | – |
| `opened-discovery` | 1482.4 → 1242.1 ms, −16.45% [−18.53%, −14.67%] | 1125.0 → 912.9 ms, −18.79% [−19.80%, −17.41%] | 1556.7 → 1320.5 ms, −15.80% [−17.74%, −13.98%] | 107.3 → 81.9 MiB, −23.69% [−23.73%, −23.61%] |
| `row-measures-type-mix` | 222.0 → 157.3 ms, −28.71% [−30.24%, −26.48%] | 71.6 → 16.6 ms, −76.65% [−77.33%, −76.03%] | 395.5 → 321.2 ms, −17.89% [−22.18%, −15.34%] | – |
