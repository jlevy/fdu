---
title: "Linux: Tier 1 against v0.8.0 on one million generated entries, a screening run"
softschema:
  contract: fdu.performance:Experiment/v1
  schema: experiment.schema.yaml
  envelope: experiment
  status: enforced
experiment:
  id: exp-256
  title: "Linux: Tier 1 against v0.8.0 on one million generated entries, a screening run"
  date: "2026-12-24"
  hypotheses:
    - H205
    - H212
    - H216
    - H217
    - H218
  subject:
    tree_label: linux-balanced-1m
    tree_root_id: 39277ed1adc02885da739508aff4a926e92de98c0d9430233f34a152e476fea2
    tree_engine_digest: 1666e9b4f78e011b835c154dba31fb8b75266fbe2344506bf3b5a60c1d33b3a2
    tree_provenance: "The 'balanced' recipe of the generated corpus in explorations/benchmarks at eabdadd9, one million entries (125,001 directories, 875,000 files), manifest hash 2fb4b026c1647cafeedd2886b24652a20aecf332b1c17ac3fc58aa42163e48ed. A generated corpus, so screening evidence only."
    tree_reconstructible: true
    tree_entries: 1000001
    tree_directories: 125001
    tree_files: 875000
    tree_symlinks: 0
    tree_apparent_bytes: 793658448
    tree_allocated_bytes: 2986741760
    tree_max_depth: 7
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
    run_artifact: docs/project/experiments/evidence/exp-256/run.json.gz
  results:
    - job: cold-scan-index
      start_state: cold
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 1893903979.5
          candidate_median: 1851534721.0
          control_p95_over_median: 1.017
          candidate_p95_over_median: 1.037
          change_pct: -2.194
          ci95_low_pct: -2.537
          ci95_high_pct: -0.494
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: noninferior
          pairs: 20
        component_ns:
          control_median: 694936866.5
          candidate_median: 683351987.5
          control_p95_over_median: 1.041
          candidate_p95_over_median: 1.087
          change_pct: -1.41
          ci95_low_pct: -2.536
          ci95_high_pct: 0.869
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 20
        cpu_ns:
          control_median: 3800436000.0
          candidate_median: 3741301000.0
          control_p95_over_median: 1.033
          candidate_p95_over_median: 1.06
          change_pct: -1.298
          ci95_low_pct: -2.277
          ci95_high_pct: 0.984
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 20
        user_cpu_ns:
          control_median: 1819040000.0
          candidate_median: 1698116500.0
          control_p95_over_median: 1.062
          candidate_p95_over_median: 1.029
          change_pct: -7.268
          ci95_low_pct: -9.383
          ci95_high_pct: -5.789
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        system_cpu_ns:
          control_median: 1988619000.0
          candidate_median: 2055523500.0
          control_p95_over_median: 1.068
          candidate_p95_over_median: 1.088
          change_pct: 5.275
          ci95_low_pct: 3.121
          ci95_high_pct: 6.819
          significant: false
          passes_acceptance: false
          ci_excludes_zero: true
          direction: regressed
          noninferiority: inferior
          pairs: 20
        peak_rss_bytes:
          control_median: 312561664.0
          candidate_median: 194525184.0
          control_p95_over_median: 1.002
          candidate_p95_over_median: 1.002
          change_pct: -37.785
          ci95_low_pct: -37.809
          ci95_high_pct: -37.752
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
          - "voluntary_context_switches exceeds its +50% regression limit"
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
          voluntary_context_switches: rejected
        policy_stable: null
        policy_rule: null
    - job: default-tree
      start_state: warm
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 702298508.0
          candidate_median: 687976653.0
          control_p95_over_median: 1.09
          candidate_p95_over_median: 1.085
          change_pct: -1.793
          ci95_low_pct: -3.537
          ci95_high_pct: -0.807
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: noninferior
          pairs: 20
        component_ns:
          control_median: 698624027.5
          candidate_median: 684343980.5
          control_p95_over_median: 1.09
          candidate_p95_over_median: 1.086
          change_pct: -1.744
          ci95_low_pct: -3.505
          ci95_high_pct: -0.818
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: noninferior
          pairs: 20
        cpu_ns:
          control_median: 2689618500.0
          candidate_median: 2641859000.0
          control_p95_over_median: 1.099
          candidate_p95_over_median: 1.086
          change_pct: -1.44
          ci95_low_pct: -2.952
          ci95_high_pct: -0.961
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: noninferior
          pairs: 20
        user_cpu_ns:
          control_median: 548231000.0
          candidate_median: 520789000.0
          control_p95_over_median: 1.084
          candidate_p95_over_median: 1.112
          change_pct: -8.455
          ci95_low_pct: -11.568
          ci95_high_pct: -2.261
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        system_cpu_ns:
          control_median: 2157713500.0
          candidate_median: 2148155000.0
          control_p95_over_median: 1.108
          candidate_p95_over_median: 1.094
          change_pct: -0.21
          ci95_low_pct: -2.441
          ci95_high_pct: 2.008
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 20
        peak_rss_bytes:
          control_median: 67203072.0
          candidate_median: 52758528.0
          control_p95_over_median: 1.082
          candidate_p95_over_median: 1.006
          change_pct: -21.494
          ci95_low_pct: -23.509
          ci95_high_pct: -20.716
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
      qualification:
        campaign_stage: discovery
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
    - job: warm-revalidate
      start_state: warm
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 2567120306.0
          candidate_median: 2368528561.5
          control_p95_over_median: 1.05
          candidate_p95_over_median: 1.036
          change_pct: -8.377
          ci95_low_pct: -9.506
          ci95_high_pct: -7.393
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        component_ns:
          control_median: 745019296.0
          candidate_median: 754988510.5
          control_p95_over_median: 1.099
          candidate_p95_over_median: 1.083
          change_pct: 1.414
          ci95_low_pct: 0.178
          ci95_high_pct: 4.166
          significant: false
          passes_acceptance: false
          ci_excludes_zero: true
          direction: regressed
          noninferiority: inconclusive
          pairs: 20
        cpu_ns:
          control_median: 4677766500.0
          candidate_median: 4505392500.0
          control_p95_over_median: 1.06
          candidate_p95_over_median: 1.071
          change_pct: -4.006
          ci95_low_pct: -5.342
          ci95_high_pct: -2.839
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        user_cpu_ns:
          control_median: 2491976000.0
          candidate_median: 2380479000.0
          control_p95_over_median: 1.036
          candidate_p95_over_median: 1.043
          change_pct: -3.535
          ci95_low_pct: -5.782
          ci95_high_pct: -2.451
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        system_cpu_ns:
          control_median: 2202861000.0
          candidate_median: 2130420000.0
          control_p95_over_median: 1.083
          candidate_p95_over_median: 1.089
          change_pct: -3.878
          ci95_low_pct: -6.646
          ci95_high_pct: -0.351
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        peak_rss_bytes:
          control_median: 418187264.0
          candidate_median: 200828928.0
          control_p95_over_median: 1.0
          candidate_p95_over_median: 1.001
          change_pct: -51.988
          ci95_low_pct: -52.008
          ci95_high_pct: -51.966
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
          control_median: 1766150594.5
          candidate_median: 1517928052.0
          control_p95_over_median: 1.006
          candidate_p95_over_median: 1.006
          change_pct: -14.09
          ci95_low_pct: -14.462
          ci95_high_pct: -13.662
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        component_ns:
          control_median: 511262836.0
          candidate_median: 214762640.5
          control_p95_over_median: 1.005
          candidate_p95_over_median: 1.014
          change_pct: -57.83
          ci95_low_pct: -58.092
          ci95_high_pct: -57.676
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        cpu_ns:
          control_median: 1765682000.0
          candidate_median: 1517044000.0
          control_p95_over_median: 1.006
          candidate_p95_over_median: 1.007
          change_pct: -14.089
          ci95_low_pct: -14.476
          ci95_high_pct: -13.665
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        user_cpu_ns:
          control_median: 1676799500.0
          candidate_median: 1480138500.0
          control_p95_over_median: 1.015
          candidate_p95_over_median: 1.011
          change_pct: -11.717
          ci95_low_pct: -12.992
          ci95_high_pct: -10.931
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        system_cpu_ns:
          control_median: 84075500.0
          candidate_median: 39943500.0
          control_p95_over_median: 1.378
          candidate_p95_over_median: 1.702
          change_pct: -57.147
          ci95_low_pct: -59.957
          ci95_high_pct: -39.69
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        blocked_ns:
          control_median: 706900.0
          candidate_median: 672241.5
          control_p95_over_median: 1.57
          candidate_p95_over_median: 1.942
          change_pct: -2.412
          ci95_low_pct: -12.743
          ci95_high_pct: 29.989
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 20
        peak_rss_bytes:
          control_median: 418191360.0
          candidate_median: 200826880.0
          control_p95_over_median: 1.001
          candidate_p95_over_median: 1.001
          change_pct: -51.976
          ci95_low_pct: -52.003
          ci95_high_pct: -51.953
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
    decision: rejected
    primary_job: default-tree
    primary_metric: wall_ns
    change_pct: -1.793
    reason: "-1.79% is under the 3% bar, and a generated tree cannot decide an accept; it screens for a regression at a million entries and finds none, with a loaded index peaking at 0.48x of v0.8.0's memory"
    commit: 3f3bb646
    kept: candidate
---
## Context

Wall time falls in all four jobs.
A warm revalidate still takes longer than a cold scan here, as it does in v0.8.0
(`fdu-stpf`): that is older than this stack, which narrows it.
The reconciliation component of the revalidate is 1.41% slower inside a run that is
8.38% faster.

Measured on a quiet 4-CPU x86_64 Linux VM (ext4, warm page cache): 20 timed trials for
each variant after 3 discarded warmups, interleaved, with no invalid sample.
The control is the v0.8.0 engine behind the current probe; the candidate is everything
since. These numbers are not comparable with the uncontrolled macOS runs of the same
jobs.

## Results

Medians, v0.8.0 → candidate, then the paired median change and its 95% interval.

| Job | Wall | Component | CPU | Peak RSS |
| --- | --- | --- | --- | --- |
| `default-tree` | 702.3 → 688.0 ms, −1.79% [−3.54%, −0.81%] | 698.6 → 684.3 ms, −1.74% [−3.50%, −0.82%] | 2689.6 → 2641.9 ms, −1.44% [−2.95%, −0.96%] | 64.1 → 50.3 MiB, −21.49% [−23.51%, −20.72%] |
| `cold-scan-index` | 1893.9 → 1851.5 ms, −2.19% [−2.54%, −0.49%] | 694.9 → 683.4 ms, −1.41% [−2.54%, +0.87%] | 3800.4 → 3741.3 ms, −1.30% [−2.28%, +0.98%] | 298.1 → 185.5 MiB, −37.78% [−37.81%, −37.75%] |
| `warm-snapshot-load` | 1766.2 → 1517.9 ms, −14.09% [−14.46%, −13.66%] | 511.3 → 214.8 ms, −57.83% [−58.09%, −57.68%] | 1765.7 → 1517.0 ms, −14.09% [−14.48%, −13.66%] | 398.8 → 191.5 MiB, −51.98% [−52.00%, −51.95%] |
| `warm-revalidate` | 2567.1 → 2368.5 ms, −8.38% [−9.51%, −7.39%] | 745.0 → 755.0 ms, +1.41% [+0.18%, +4.17%] | 4677.8 → 4505.4 ms, −4.01% [−5.34%, −2.84%] | 398.8 → 191.5 MiB, −51.99% [−52.01%, −51.97%] |
