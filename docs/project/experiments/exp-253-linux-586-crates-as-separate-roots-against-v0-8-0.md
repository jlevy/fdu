---
title: "Linux: 586 crates as separate roots against v0.8.0"
softschema:
  contract: fdu.performance:Experiment/v1
  schema: experiment.schema.yaml
  envelope: experiment
  status: enforced
experiment:
  id: exp-253
  title: "Linux: 586 crates as separate roots against v0.8.0"
  date: "2026-12-24"
  hypotheses:
    - H222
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
    run_artifact: docs/project/experiments/evidence/exp-253/run.json.gz
  results:
    - job: roots-default-tree
      start_state: cold
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 179905899.5
          candidate_median: 47195492.5
          control_p95_over_median: 1.046
          candidate_p95_over_median: 1.032
          change_pct: -73.6
          ci95_low_pct: -74.53
          ci95_high_pct: -73.121
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        component_ns:
          control_median: 177183113.5
          candidate_median: 44347409.0
          control_p95_over_median: 1.046
          candidate_p95_over_median: 1.033
          change_pct: -74.942
          ci95_low_pct: -75.633
          ci95_high_pct: -74.517
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        cpu_ns:
          control_median: 335811500.0
          candidate_median: 122896500.0
          control_p95_over_median: 1.054
          candidate_p95_over_median: 1.027
          change_pct: -63.633
          ci95_low_pct: -64.628
          ci95_high_pct: -62.872
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        user_cpu_ns:
          control_median: 88817500.0
          candidate_median: 36000000.0
          control_p95_over_median: 1.199
          candidate_p95_over_median: 1.392
          change_pct: -56.68
          ci95_low_pct: -63.335
          ci95_high_pct: -50.812
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        system_cpu_ns:
          control_median: 248223500.0
          candidate_median: 86491000.0
          control_p95_over_median: 1.12
          candidate_p95_over_median: 1.106
          change_pct: -66.425
          ci95_low_pct: -69.01
          ci95_high_pct: -64.578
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
    - job: roots-summary
      start_state: cold
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 149575746.5
          candidate_median: 37324500.0
          control_p95_over_median: 1.033
          candidate_p95_over_median: 1.039
          change_pct: -74.795
          ci95_low_pct: -75.479
          ci95_high_pct: -74.623
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        component_ns:
          control_median: 146957552.5
          candidate_median: 34630202.0
          control_p95_over_median: 1.031
          candidate_p95_over_median: 1.037
          change_pct: -76.218
          ci95_low_pct: -76.737
          ci95_high_pct: -76.016
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        cpu_ns:
          control_median: 285145000.0
          candidate_median: 107673500.0
          control_p95_over_median: 1.039
          candidate_p95_over_median: 1.034
          change_pct: -62.233
          ci95_low_pct: -62.74
          ci95_high_pct: -61.782
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        user_cpu_ns:
          control_median: 73977500.0
          candidate_median: 26064000.0
          control_p95_over_median: 1.259
          candidate_p95_over_median: 1.689
          change_pct: -66.804
          ci95_low_pct: -69.351
          ci95_high_pct: -58.164
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        system_cpu_ns:
          control_median: 212615000.0
          candidate_median: 80902000.0
          control_p95_over_median: 1.118
          candidate_p95_over_median: 1.197
          change_pct: -61.533
          ci95_low_pct: -63.333
          ci95_high_pct: -59.486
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
          - peak_rss_bytes is missing a paired percent interval
          - "minor_faults exceeds its +10% regression limit"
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
          minor_faults: rejected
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
    primary_job: roots-default-tree
    primary_metric: wall_ns
    change_pct: -73.6
    reason: "The shared pool takes 0.26x of v0.8.0's wall time and 0.36x of its CPU time over 586 small roots"
    commit: 3f3bb646
    kept: candidate
---
## Context

The pool here is the amended one: at least 8 roots per worker, and a root past 256
entries is given back to the caller’s own workers.

Measured on a quiet 4-CPU x86_64 Linux VM (ext4, warm page cache): 20 timed trials for
each variant after 3 discarded warmups, interleaved, with no invalid sample.
The control is the v0.8.0 engine behind the current probe; the candidate is everything
since. These numbers are not comparable with the uncontrolled macOS runs of the same
jobs.

The shapes where the pool gives roots back, which this tree hardly has, are measured in
`docs/project/experiments/evidence/exp-253/pool-shapes.txt`, with peak memory.

## Results

Medians, v0.8.0 → candidate, then the paired median change and its 95% interval.

| Job | Wall | Component | CPU | Peak RSS |
| --- | --- | --- | --- | --- |
| `roots-default-tree` | 179.9 → 47.2 ms, −73.60% [−74.53%, −73.12%] | 177.2 → 44.3 ms, −74.94% [−75.63%, −74.52%] | 335.8 → 122.9 ms, −63.63% [−64.63%, −62.87%] | – |
| `roots-summary` | 149.6 → 37.3 ms, −74.80% [−75.48%, −74.62%] | 147.0 → 34.6 ms, −76.22% [−76.74%, −76.02%] | 285.1 → 107.7 ms, −62.23% [−62.74%, −61.78%] | – |
