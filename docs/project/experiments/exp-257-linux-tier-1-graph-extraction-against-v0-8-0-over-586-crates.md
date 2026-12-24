---
title: "Linux: Tier 1 graph extraction against v0.8.0 over 586 crates"
softschema:
  contract: fdu.performance:Experiment/v1
  schema: experiment.schema.yaml
  envelope: experiment
  status: enforced
experiment:
  id: exp-257
  title: "Linux: Tier 1 graph extraction against v0.8.0 over 586 crates"
  date: "2026-12-24"
  hypotheses:
    - H209
    - H210
    - H211
  subject:
    tree_label: cargo-crates-frozen
    tree_root_id: 1a3f15bdd5cb49115bd9e42f1a0386da5dc98c0e796ba50ed904037e896b9ac1
    tree_engine_digest: 6347a90b6b55e61732a95a8da1e6b66c1a97aae9cb83d9c92c8ffcdf25460cad
    tree_provenance: "A frozen copy of this host's cargo registry source cache for the crates.io index, holding only the 586 fully unpacked crate directories at its top level (the shape --child-roots needs). Populated by cargo fetch --locked of the fdu workspace at eabdadd9 and cargo install --locked of cargo-deny 0.20.2, du-dust 1.2.5, parallel-disk-usage 0.24.0, dua-cli 2.45.0, and diskus 0.9.0. Shape depends on which lockfiles were fetched, so it is not a recipe another machine can follow exactly. Screening only (under 50k entries); the Tier 2 multi-root subject."
    tree_reconstructible: false
    tree_entries: 30833
    tree_directories: 4669
    tree_files: 26164
    tree_symlinks: 0
    tree_apparent_bytes: 329418705
    tree_allocated_bytes: 397234176
    tree_max_depth: 9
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
    run_artifact: docs/project/experiments/evidence/exp-257/run.json.gz
  results:
    - job: graph-extract
      start_state: cold
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 33874781653.0
          candidate_median: 9751919665.0
          control_p95_over_median: 1.076
          candidate_p95_over_median: 1.14
          change_pct: -71.671
          ci95_low_pct: -72.704
          ci95_high_pct: -71.043
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        component_ns:
          control_median: 33783944806.0
          candidate_median: 9665130647.5
          control_p95_over_median: 1.076
          candidate_p95_over_median: 1.14
          change_pct: -71.836
          ci95_low_pct: -72.888
          ci95_high_pct: -71.216
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        cpu_ns:
          control_median: 33702358000.0
          candidate_median: 32081430000.0
          control_p95_over_median: 1.076
          candidate_p95_over_median: 1.147
          change_pct: -6.91
          ci95_low_pct: -11.867
          ci95_high_pct: -5.006
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        user_cpu_ns:
          control_median: 31490046500.0
          candidate_median: 30861295000.0
          control_p95_over_median: 1.075
          candidate_p95_over_median: 1.145
          change_pct: -4.591
          ci95_low_pct: -9.696
          ci95_high_pct: -1.996
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        system_cpu_ns:
          control_median: 2114423500.0
          candidate_median: 1198508000.0
          control_p95_over_median: 1.161
          candidate_p95_over_median: 1.231
          change_pct: -42.868
          ci95_low_pct: -46.056
          ci95_high_pct: -40.407
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        peak_rss_bytes:
          control_median: 351784960.0
          candidate_median: 376379392.0
          control_p95_over_median: 1.001
          candidate_p95_over_median: 1.005
          change_pct: 7.096
          ci95_low_pct: 6.827
          ci95_high_pct: 7.209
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
          control_median: 103901431.0
          candidate_median: 96691501.5
          control_p95_over_median: 1.069
          candidate_p95_over_median: 1.225
          change_pct: -6.56
          ci95_low_pct: -7.888
          ci95_high_pct: -4.715
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        component_ns:
          control_median: 31216029.0
          candidate_median: 25507034.0
          control_p95_over_median: 1.022
          candidate_p95_over_median: 1.515
          change_pct: -18.137
          ci95_low_pct: -18.753
          ci95_high_pct: -16.439
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        cpu_ns:
          control_median: 219162000.0
          candidate_median: 204282500.0
          control_p95_over_median: 1.052
          candidate_p95_over_median: 1.161
          change_pct: -4.02
          ci95_low_pct: -6.44
          ci95_high_pct: -0.984
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        user_cpu_ns:
          control_median: 87126000.0
          candidate_median: 78392500.0
          control_p95_over_median: 1.125
          candidate_p95_over_median: 1.242
          change_pct: -9.895
          ci95_low_pct: -18.242
          ci95_high_pct: 5.118
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 20
        system_cpu_ns:
          control_median: 134858000.0
          candidate_median: 130307000.0
          control_p95_over_median: 1.081
          candidate_p95_over_median: 1.153
          change_pct: -2.189
          ci95_low_pct: -5.132
          ci95_high_pct: 2.118
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 20
      qualification:
        campaign_stage: discovery
        classification: inferior
        confirmable: false
        major_fault_delta_limit: 0.0
        noninferiority_margin_pct: 3.0
        reasons:
          - peak_rss_bytes is missing a paired percent interval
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
    change_pct: -71.671
    reason: "6.5 million lines of Rust in 0.28x of v0.8.0's wall time, with peak memory up 7%"
    commit: 3f3bb646
    kept: candidate
---
## Context

The peak the parallel parsers add is not a fixed amount: single readings of v0.8.0 and
three of the candidate, over copies of these crates, went from 335 to about 360 MiB for
one copy, 385 to 472–495 MiB for two, and 408 to 476–516 MiB for four.

One copy is about the most a graph holds.
Past 2,000,000 definitions in all (`max_total_entities`), v0.8.0 and the candidate alike
leave the remaining files out, say so in the summary’s `capped_files`, and exit with
status 2; four copies, 26 million lines, kept 26,336 of 65,068 source files.
Both still parse every file, so four copies took 118 s against 30 to 34 s.

Measured on a quiet 4-CPU x86_64 Linux VM (ext4, warm page cache): 20 timed trials for
each variant after 3 discarded warmups, interleaved, with no invalid sample.
The control is the v0.8.0 engine behind the current probe; the candidate is everything
since. These numbers are not comparable with the uncontrolled macOS runs of the same
jobs.

## Results

Medians, v0.8.0 → candidate, then the paired median change and its 95% interval.

| Job | Wall | Component | CPU | Peak RSS |
| --- | --- | --- | --- | --- |
| `graph-extract` | 33874.8 → 9751.9 ms, −71.67% [−72.70%, −71.04%] | 33783.9 → 9665.1 ms, −71.84% [−72.89%, −71.22%] | 33702.4 → 32081.4 ms, −6.91% [−11.87%, −5.01%] | 335.5 → 358.9 MiB, +7.10% [+6.83%, +7.21%] |
| `graph-metadata` | 103.9 → 96.7 ms, −6.56% [−7.89%, −4.71%] | 31.2 → 25.5 ms, −18.14% [−18.75%, −16.44%] | 219.2 → 204.3 ms, −4.02% [−6.44%, −0.98%] | – |
