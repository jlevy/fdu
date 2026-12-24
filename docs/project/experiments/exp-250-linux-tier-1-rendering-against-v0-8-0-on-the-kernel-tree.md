---
title: "Linux: Tier 1 rendering against v0.8.0 on the kernel tree"
softschema:
  contract: fdu.performance:Experiment/v1
  schema: experiment.schema.yaml
  envelope: experiment
  status: enforced
experiment:
  id: exp-250
  title: "Linux: Tier 1 rendering against v0.8.0 on the kernel tree"
  date: "2026-12-24"
  hypotheses:
    - H203
    - H204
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
    run_artifact: docs/project/experiments/evidence/exp-250/run.json.gz
  results:
    - job: render-json
      start_state: cold
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 582229953.5
          candidate_median: 535000137.5
          control_p95_over_median: 1.281
          candidate_p95_over_median: 1.326
          change_pct: -4.595
          ci95_low_pct: -8.171
          ci95_high_pct: -2.183
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        component_ns:
          control_median: 146552123.5
          candidate_median: 164645224.0
          control_p95_over_median: 1.4
          candidate_p95_over_median: 1.304
          change_pct: 11.081
          ci95_low_pct: 8.138
          ci95_high_pct: 15.523
          significant: false
          passes_acceptance: false
          ci_excludes_zero: true
          direction: regressed
          noninferiority: inferior
          pairs: 20
        cpu_ns:
          control_median: 758601000.0
          candidate_median: 704423000.0
          control_p95_over_median: 1.236
          candidate_p95_over_median: 1.289
          change_pct: -4.756
          ci95_low_pct: -8.586
          ci95_high_pct: -1.642
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        user_cpu_ns:
          control_median: 558078500.0
          candidate_median: 518695500.0
          control_p95_over_median: 1.297
          candidate_p95_over_median: 1.299
          change_pct: -7.308
          ci95_low_pct: -9.715
          ci95_high_pct: -2.491
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        system_cpu_ns:
          control_median: 192291500.0
          candidate_median: 191088500.0
          control_p95_over_median: 1.129
          candidate_p95_over_median: 1.225
          change_pct: -0.207
          ci95_low_pct: -7.67
          ci95_high_pct: 9.06
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 20
        peak_rss_bytes:
          control_median: 114360320.0
          candidate_median: 103747584.0
          control_p95_over_median: 1.025
          candidate_p95_over_median: 1.029
          change_pct: -8.743
          ci95_low_pct: -10.337
          ci95_high_pct: -7.809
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
    - job: render-long
      start_state: cold
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 475723619.5
          candidate_median: 377090114.0
          control_p95_over_median: 1.412
          candidate_p95_over_median: 1.32
          change_pct: -20.439
          ci95_low_pct: -22.996
          ci95_high_pct: -19.392
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        component_ns:
          control_median: 59390271.5
          candidate_median: 10544479.0
          control_p95_over_median: 1.768
          candidate_p95_over_median: 1.506
          change_pct: -82.365
          ci95_low_pct: -82.769
          ci95_high_pct: -81.886
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        cpu_ns:
          control_median: 656104000.0
          candidate_median: 544363500.0
          control_p95_over_median: 1.303
          candidate_p95_over_median: 1.213
          change_pct: -15.984
          ci95_low_pct: -20.733
          ci95_high_pct: -14.759
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        user_cpu_ns:
          control_median: 463946000.0
          candidate_median: 363660000.0
          control_p95_over_median: 1.408
          candidate_p95_over_median: 1.335
          change_pct: -21.523
          ci95_low_pct: -28.541
          ci95_high_pct: -17.212
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        system_cpu_ns:
          control_median: 193313000.0
          candidate_median: 191484000.0
          control_p95_over_median: 1.14
          candidate_p95_over_median: 1.116
          change_pct: -5.812
          ci95_low_pct: -10.403
          ci95_high_pct: 5.602
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 20
        peak_rss_bytes:
          control_median: 113446912.0
          candidate_median: 104108032.0
          control_p95_over_median: 1.034
          candidate_p95_over_median: 1.013
          change_pct: -8.511
          ci95_low_pct: -9.625
          ci95_high_pct: -7.7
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
    - job: render-paths
      start_state: cold
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 443519068.0
          candidate_median: 364618160.5
          control_p95_over_median: 1.077
          candidate_p95_over_median: 1.028
          change_pct: -17.764
          ci95_low_pct: -18.369
          ci95_high_pct: -16.565
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        component_ns:
          control_median: 39945911.5
          candidate_median: 5943183.5
          control_p95_over_median: 1.135
          candidate_p95_over_median: 1.101
          change_pct: -85.071
          ci95_low_pct: -85.342
          ci95_high_pct: -84.656
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        cpu_ns:
          control_median: 612988500.0
          candidate_median: 525378500.0
          control_p95_over_median: 1.063
          candidate_p95_over_median: 1.068
          change_pct: -14.418
          ci95_low_pct: -16.218
          ci95_high_pct: -12.758
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        user_cpu_ns:
          control_median: 429630500.0
          candidate_median: 347455000.0
          control_p95_over_median: 1.051
          candidate_p95_over_median: 1.093
          change_pct: -17.505
          ci95_low_pct: -19.541
          ci95_high_pct: -15.192
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        system_cpu_ns:
          control_median: 187711500.0
          candidate_median: 171520000.0
          control_p95_over_median: 1.122
          candidate_p95_over_median: 1.207
          change_pct: -7.567
          ci95_low_pct: -13.684
          ci95_high_pct: 0.442
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 20
        peak_rss_bytes:
          control_median: 113270784.0
          candidate_median: 103583744.0
          control_p95_over_median: 1.032
          candidate_p95_over_median: 1.022
          change_pct: -8.917
          ci95_low_pct: -9.552
          ci95_high_pct: -8.314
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
    - job: render-yaml
      start_state: cold
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 553974741.0
          candidate_median: 505758060.5
          control_p95_over_median: 1.402
          candidate_p95_over_median: 1.223
          change_pct: -7.39
          ci95_low_pct: -19.458
          ci95_high_pct: -6.644
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        component_ns:
          control_median: 139624535.5
          candidate_median: 136842507.5
          control_p95_over_median: 1.576
          candidate_p95_over_median: 1.376
          change_pct: -0.714
          ci95_low_pct: -15.215
          ci95_high_pct: 1.64
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 20
        cpu_ns:
          control_median: 728984000.0
          candidate_median: 675553500.0
          control_p95_over_median: 1.311
          candidate_p95_over_median: 1.174
          change_pct: -7.374
          ci95_low_pct: -15.753
          ci95_high_pct: -6.199
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        user_cpu_ns:
          control_median: 543414500.0
          candidate_median: 494440500.0
          control_p95_over_median: 1.406
          candidate_p95_over_median: 1.258
          change_pct: -10.74
          ci95_low_pct: -21.969
          ci95_high_pct: -6.549
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        system_cpu_ns:
          control_median: 188494000.0
          candidate_median: 186434500.0
          control_p95_over_median: 1.104
          candidate_p95_over_median: 1.136
          change_pct: -2.476
          ci95_low_pct: -7.691
          ci95_high_pct: 4.715
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 20
        peak_rss_bytes:
          control_median: 113713152.0
          candidate_median: 104062976.0
          control_p95_over_median: 1.022
          candidate_p95_over_median: 1.021
          change_pct: -8.337
          ci95_low_pct: -9.138
          ci95_high_pct: -7.633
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
    primary_job: render-long
    primary_metric: wall_ns
    change_pct: -20.439
    reason: "Flat output is formatted in under a fifth of v0.8.0's time; JSON and YAML are 5% to 7% faster end to end"
    commit: 3f3bb646
    kept: candidate
---
## Context

The `render-json` component is slower because the probe’s writer only counts bytes, so
v0.8.0’s unbuffered small writes cost it nothing, while `IoFmt` now copies them into a
buffer. The command writing the whole tree to a file or a pipe shows the real effect:
over 25 interleaved pairs, JSON takes 0.80x [0.78, 0.80] of v0.8.0’s wall time to a file
and 0.82x [0.80, 0.85] to a pipe, JSONL 0.84x and 0.86x, and YAML 0.83x and 0.84x, with
output of equal length.

Measured on a quiet 4-CPU x86_64 Linux VM (ext4, warm page cache): 20 timed trials for
each variant after 3 discarded warmups, interleaved, with no invalid sample.
The control is the v0.8.0 engine behind the current probe; the candidate is everything
since. These numbers are not comparable with the uncontrolled macOS runs of the same
jobs.

It includes the file-row name ties broken without a lossy copy (`2a785708`).

## Results

Medians, v0.8.0 → candidate, then the paired median change and its 95% interval.

| Job | Wall | Component | CPU | Peak RSS |
| --- | --- | --- | --- | --- |
| `render-paths` | 443.5 → 364.6 ms, −17.76% [−18.37%, −16.57%] | 39.9 → 5.9 ms, −85.07% [−85.34%, −84.66%] | 613.0 → 525.4 ms, −14.42% [−16.22%, −12.76%] | 108.0 → 98.8 MiB, −8.92% [−9.55%, −8.31%] |
| `render-long` | 475.7 → 377.1 ms, −20.44% [−23.00%, −19.39%] | 59.4 → 10.5 ms, −82.36% [−82.77%, −81.89%] | 656.1 → 544.4 ms, −15.98% [−20.73%, −14.76%] | 108.2 → 99.3 MiB, −8.51% [−9.62%, −7.70%] |
| `render-json` | 582.2 → 535.0 ms, −4.59% [−8.17%, −2.18%] | 146.6 → 164.6 ms, +11.08% [+8.14%, +15.52%] | 758.6 → 704.4 ms, −4.76% [−8.59%, −1.64%] | 109.1 → 98.9 MiB, −8.74% [−10.34%, −7.81%] |
| `render-yaml` | 554.0 → 505.8 ms, −7.39% [−19.46%, −6.64%] | 139.6 → 136.8 ms, −0.71% [−15.21%, +1.64%] | 729.0 → 675.6 ms, −7.37% [−15.75%, −6.20%] | 108.4 → 99.2 MiB, −8.34% [−9.14%, −7.63%] |
