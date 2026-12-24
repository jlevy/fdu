---
title: "Linux: Tier 1 graph extraction against v0.8.0 on fdu's own source"
softschema:
  contract: fdu.performance:Experiment/v1
  schema: experiment.schema.yaml
  envelope: experiment
  status: enforced
experiment:
  id: exp-252
  title: "Linux: Tier 1 graph extraction against v0.8.0 on fdu's own source"
  date: "2026-12-24"
  hypotheses:
    - H209
    - H210
    - H211
  subject:
    tree_label: fdu-source
    tree_root_id: 2b7333619122806b0cc2ca87acd330f79bad689eea2917f7a3e3e50d9f981957
    tree_engine_digest: bfd1e64e4d3b8b92c07abe4cc7260265cc39c2ccebb2b3b3599e2903a7e6f402
    tree_provenance: "git archive of the fdu repository at eabdadd9363611f1b71621810e9e0222276e4381 (the Tier 2 handoff stack tip), extracted without .git or target. Reconstructible: git archive --format=tar eabdadd9363611f1b71621810e9e0222276e4381 | tar -xf -. Screening only (under 50k entries); the multi-language graph-extract subject."
    tree_reconstructible: true
    tree_entries: 1600
    tree_directories: 244
    tree_files: 1356
    tree_symlinks: 0
    tree_apparent_bytes: 46290707
    tree_allocated_bytes: 49246208
    tree_max_depth: 8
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
      sha256: 33b1307050789ee398b6d6965e5b46e43499152733e48e21883b6fca511ad132
      size_bytes: 9061480
      args: []
    candidate_binary:
      name: candidate
      sha256: f70db189049615386d28a4009bcf0d72b06724e626fd94fbf872938c74c3c1d3
      size_bytes: 9246624
      args: []
    toolchain: rustc 1.100.0 (0ef1bc386 2026-11-09)
    build_profile: release
    campaign_stage: discovery
    confidence_interval: paired-bootstrap-median-95-v1
    stopping_rule: fixed-N-no-optional-stopping-v1
    run_artifact: docs/project/experiments/evidence/exp-252/run.json.gz
  results:
    - job: graph-extract
      start_state: cold
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 961356394.5
          candidate_median: 349275915.0
          control_p95_over_median: 1.04
          candidate_p95_over_median: 1.144
          change_pct: -64.469
          ci95_low_pct: -65.6
          ci95_high_pct: -61.278
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        component_ns:
          control_median: 954380803.0
          candidate_median: 340444801.5
          control_p95_over_median: 1.04
          candidate_p95_over_median: 1.145
          change_pct: -65.077
          ci95_low_pct: -66.214
          ci95_high_pct: -61.899
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        cpu_ns:
          control_median: 963681500.0
          candidate_median: 965734500.0
          control_p95_over_median: 1.038
          candidate_p95_over_median: 1.282
          change_pct: 0.075
          ci95_low_pct: -3.966
          ci95_high_pct: 11.369
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 20
        user_cpu_ns:
          control_median: 928525500.0
          candidate_median: 892790000.0
          control_p95_over_median: 1.05
          candidate_p95_over_median: 1.333
          change_pct: -3.17
          ci95_low_pct: -6.817
          ci95_high_pct: 10.671
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 20
        system_cpu_ns:
          control_median: 40134000.0
          candidate_median: 56990000.0
          control_p95_over_median: 1.4
          candidate_p95_over_median: 1.352
          change_pct: 55.817
          ci95_low_pct: 31.573
          ci95_high_pct: 71.679
          significant: false
          passes_acceptance: false
          ci_excludes_zero: true
          direction: regressed
          noninferiority: inferior
          pairs: 20
        peak_rss_bytes:
          control_median: 46872576.0
          candidate_median: 91123712.0
          control_p95_over_median: 1.004
          candidate_p95_over_median: 1.018
          change_pct: 95.43
          ci95_low_pct: 94.252
          ci95_high_pct: 98.011
          significant: false
          passes_acceptance: false
          ci_excludes_zero: true
          direction: regressed
          noninferiority: inferior
          pairs: 20
      qualification:
        campaign_stage: discovery
        classification: inferior
        confirmable: false
        major_fault_delta_limit: 0.0
        noninferiority_margin_pct: 3.0
        reasons:
          - "peak_rss_bytes exceeds its +5% regression limit"
          - "minor_faults exceeds its +10% regression limit"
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
          minor_faults: rejected
          peak_rss_bytes: rejected
          system_cpu_ns: within-limit
          voluntary_context_switches: rejected
        policy_stable: null
        policy_rule: null
    - job: graph-metadata
      start_state: cold
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 7702130.0
          candidate_median: 7206329.5
          control_p95_over_median: 1.129
          candidate_p95_over_median: 1.13
          change_pct: -2.343
          ci95_low_pct: -11.914
          ci95_high_pct: 3.366
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 20
        component_ns:
          control_median: 1797077.5
          candidate_median: 1432073.0
          control_p95_over_median: 1.13
          candidate_p95_over_median: 1.086
          change_pct: -20.796
          ci95_low_pct: -21.215
          ci95_high_pct: -19.747
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        cpu_ns:
          control_median: 11789000.0
          candidate_median: 10959000.0
          control_p95_over_median: 1.122
          candidate_p95_over_median: 1.134
          change_pct: -4.892
          ci95_low_pct: -9.476
          ci95_high_pct: 3.324
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 20
        user_cpu_ns:
          control_median: 7492500.0
          candidate_median: 5751500.0
          control_p95_over_median: 1.761
          candidate_p95_over_median: 2.023
          change_pct: -16.373
          ci95_low_pct: -53.006
          ci95_high_pct: 20.487
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 20
        system_cpu_ns:
          control_median: 4750500.0
          candidate_median: 5390500.0
          control_p95_over_median: 1.757
          candidate_p95_over_median: 1.93
          change_pct: -15.448
          ci95_low_pct: -100.0
          ci95_high_pct: 26.754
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
  reference_tools: []
  complexity:
    lines_changed: 0
    new_dependencies: []
    new_unsafe_blocks: 0
    new_failure_modes: []
    notes: ""
  verdict:
    decision: accepted
    primary_job: graph-extract
    primary_metric: wall_ns
    change_pct: -64.469
    reason: "0.36x of v0.8.0's wall time for the same CPU, with peak memory up from 45 to 87 MiB, which the maintainer accepted for the speed"
    commit: 3f3bb646
    kept: candidate
---
## Context

The parallel pipeline parses on every CPU at once, so its peak holds several parsers’
state. v0.8.0 parsed one file at a time.
The maintainer accepted this peak on 2026-12-24: a speedup is worth memory that fits
easily in a modern machine.

Measured on a quiet 4-CPU x86_64 Linux VM (ext4, warm page cache): 20 timed trials for
each variant after 3 discarded warmups, interleaved, with no invalid sample.
The control is the v0.8.0 engine behind the current probe; the candidate is everything
since. These numbers are not comparable with the uncontrolled macOS runs of the same
jobs.

It includes #506’s graph fixes: 8 MiB worker stacks (`9538a5bf`), the span table cleared
after every file (`9a3ec43b`), the bound on what workers keep by parse size
(`1a1a9623`), and every waiting worker woken for a queued file (`8754cfb3`).

## Results

Medians, v0.8.0 → candidate, then the paired median change and its 95% interval.

| Job | Wall | Component | CPU | Peak RSS |
| --- | --- | --- | --- | --- |
| `graph-extract` | 961.4 → 349.3 ms, −64.47% [−65.60%, −61.28%] | 954.4 → 340.4 ms, −65.08% [−66.21%, −61.90%] | 963.7 → 965.7 ms, +0.07% [−3.97%, +11.37%] | 44.7 → 86.9 MiB, +95.43% [+94.25%, +98.01%] |
| `graph-metadata` | 7.7 → 7.2 ms, −2.34% [−11.91%, +3.37%] | 1.8 → 1.4 ms, −20.80% [−21.21%, −19.75%] | 11.8 → 11.0 ms, −4.89% [−9.48%, +3.32%] | – |
