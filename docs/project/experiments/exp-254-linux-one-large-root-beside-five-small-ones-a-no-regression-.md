---
title: "Linux: one large root beside five small ones, a no-regression check"
softschema:
  contract: fdu.performance:Experiment/v1
  schema: experiment.schema.yaml
  envelope: experiment
  status: enforced
experiment:
  id: exp-254
  title: "Linux: one large root beside five small ones, a no-regression check"
  date: "2026-12-24"
  hypotheses:
    - H222
  subject:
    tree_label: uneven-roots
    tree_root_id: 66649f8e3d134af03cc1144d8014591a50cecb5dcabb5d7fe46cede81a63f665
    tree_engine_digest: d100abbc0dd047955c301a25a05821057410ecc8ac4846a36b414c45520b19ad
    tree_provenance: "Six directories measured as six roots: a copy of linux-v6.12 and five small crates copied from cargo-crates-frozen. The shape a worker pool shared between roots can slow down, since one root holds almost everything."
    tree_reconstructible: false
    tree_entries: 92670
    tree_directories: 5801
    tree_files: 86807
    tree_symlinks: 62
    tree_apparent_bytes: 1761522958
    tree_allocated_bytes: 1968140288
    tree_max_depth: 15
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
      args:
        - "--child-roots"
    candidate_binary:
      name: candidate
      sha256: 160f2dd09eb18201cd9fb60b94cbd32e4c490b97a75e20ff019c1ea45174cefe
      size_bytes: 5210376
      args:
        - "--child-roots"
    toolchain: rustc 1.100.0 (0ef1bc386 2026-11-09)
    build_profile: release
    campaign_stage: discovery
    confidence_interval: paired-bootstrap-median-95-v1
    stopping_rule: fixed-N-no-optional-stopping-v1
    run_artifact: docs/project/experiments/evidence/exp-254/run.json.gz
  results:
    - job: roots-default-tree
      start_state: cold
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 44880846.5
          candidate_median: 44351221.5
          control_p95_over_median: 1.056
          candidate_p95_over_median: 1.072
          change_pct: -1.499
          ci95_low_pct: -3.689
          ci95_high_pct: 0.968
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 20
        component_ns:
          control_median: 42676420.0
          candidate_median: 42162597.5
          control_p95_over_median: 1.061
          candidate_p95_over_median: 1.075
          change_pct: -1.167
          ci95_low_pct: -3.784
          ci95_high_pct: 1.457
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 20
        cpu_ns:
          control_median: 153339000.0
          candidate_median: 153326000.0
          control_p95_over_median: 1.055
          candidate_p95_over_median: 1.037
          change_pct: -0.765
          ci95_low_pct: -2.684
          ci95_high_pct: 1.837
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 20
        user_cpu_ns:
          control_median: 54030500.0
          candidate_median: 44924500.0
          control_p95_over_median: 1.267
          candidate_p95_over_median: 1.201
          change_pct: -12.612
          ci95_low_pct: -30.47
          ci95_high_pct: -7.874
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        system_cpu_ns:
          control_median: 101449500.0
          candidate_median: 105566000.0
          control_p95_over_median: 1.086
          candidate_p95_over_median: 1.19
          change_pct: 7.493
          ci95_low_pct: 0.969
          ci95_high_pct: 20.477
          significant: false
          passes_acceptance: false
          ci_excludes_zero: true
          direction: regressed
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
    - job: roots-summary
      start_state: cold
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 44581141.0
          candidate_median: 44073566.5
          control_p95_over_median: 1.161
          candidate_p95_over_median: 1.178
          change_pct: -1.538
          ci95_low_pct: -4.538
          ci95_high_pct: 4.311
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 20
        component_ns:
          control_median: 42550442.5
          candidate_median: 41887170.5
          control_p95_over_median: 1.163
          candidate_p95_over_median: 1.182
          change_pct: -1.385
          ci95_low_pct: -3.922
          ci95_high_pct: 3.049
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 20
        cpu_ns:
          control_median: 154600000.0
          candidate_median: 152171500.0
          control_p95_over_median: 1.198
          candidate_p95_over_median: 1.227
          change_pct: -0.756
          ci95_low_pct: -3.589
          ci95_high_pct: 1.793
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 20
        user_cpu_ns:
          control_median: 40411500.0
          candidate_median: 43171500.0
          control_p95_over_median: 1.718
          candidate_p95_over_median: 1.362
          change_pct: 1.117
          ci95_low_pct: -20.825
          ci95_high_pct: 29.647
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 20
        system_cpu_ns:
          control_median: 118613500.0
          candidate_median: 114682500.0
          control_p95_over_median: 1.154
          candidate_p95_over_median: 1.282
          change_pct: -4.457
          ci95_low_pct: -10.042
          ci95_high_pct: 10.994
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
    decision: rejected
    primary_job: roots-default-tree
    primary_metric: wall_ns
    change_pct: -1.499
    reason: "No gain to accept, and none was the aim: level with v0.8.0 on the shape an unbounded pool slowed about 2.4x: wall -1.50% [-3.69%, +0.97%]"
    commit: 3f3bb646
    kept: candidate
---
## Context

Six roots are below the pool’s threshold, so they run one after another with the
caller’s workers, as v0.8.0 ran them.
This is the shape the first version of the pool slowed; the recorder calls a run without
a gain rejected, and the change ships on `exp-248` and `exp-253`.

Measured on a quiet 4-CPU x86_64 Linux VM (ext4, warm page cache): 20 timed trials for
each variant after 3 discarded warmups, interleaved, with no invalid sample.
The control is the v0.8.0 engine behind the current probe; the candidate is everything
since. These numbers are not comparable with the uncontrolled macOS runs of the same
jobs.

## Results

Medians, v0.8.0 → candidate, then the paired median change and its 95% interval.

| Job | Wall | Component | CPU | Peak RSS |
| --- | --- | --- | --- | --- |
| `roots-default-tree` | 44.9 → 44.4 ms, −1.50% [−3.69%, +0.97%] | 42.7 → 42.2 ms, −1.17% [−3.78%, +1.46%] | 153.3 → 153.3 ms, −0.77% [−2.68%, +1.84%] | – |
| `roots-summary` | 44.6 → 44.1 ms, −1.54% [−4.54%, +4.31%] | 42.6 → 41.9 ms, −1.39% [−3.92%, +3.05%] | 154.6 → 152.2 ms, −0.76% [−3.59%, +1.79%] | – |
