---
title: "Campaign 3 v0.8.0 macOS baseline on fdu-v0.8.0-source (graph-extract, content, alternating units)"
softschema:
  contract: fdu.performance:Experiment/v1
  schema: experiment.schema.yaml
  envelope: experiment
  status: enforced
experiment:
  id: exp-238
  title: "Campaign 3 v0.8.0 macOS baseline on fdu-v0.8.0-source (graph-extract, content, alternating units)"
  date: "2026-12-23"
  hypotheses: []
  subject:
    tree_label: fdu-v0.8.0-source
    tree_root_id: 87fd3b3fef37e38f5794ed7083085fa2b799bced33a350c9ee49b26f70900dc5
    tree_engine_digest: dd62292bee6fde433572840dbf9715b217ff0046c84f519a328530aa53fdbd3d
    tree_provenance: "Exact git archive of jlevy/fdu at commit 016c41dde (v0.8.0 release standing), reconstructed via git archive 016c41dde."
    tree_reconstructible: true
    tree_entries: 1567
    tree_directories: 231
    tree_files: 1336
    tree_symlinks: 0
    tree_apparent_bytes: 45456113
    tree_allocated_bytes: 48381952
    tree_max_depth: 8
    tree_mutated_during_run: false
    host_cpu: Apple M1 Pro
    host_arch: arm64
    host_cores: 10
    host_performance_cores: 8
    host_efficiency_cores: 2
    host_memory_bytes: 34359738368
    host_system: Darwin 25.5.0
    filesystem: hfs
    host_virtualization: bare-metal
    os_cache: warm-steady
  method:
    trials: 12
    warmups: 3
    interleaved: true
    control: "v0.8.0 @ 016c41dde (probe 110bdf253)"
    candidate: none; Campaign 3 M1 baseline
    control_binary:
      name: control
      sha256: 51a56fb66ee69d955240abdb5318c279a7e9cf299f7a5840a0e672def7702786
      size_bytes: 8026208
      args: []
    candidate_binary:
      name: control
      sha256: 51a56fb66ee69d955240abdb5318c279a7e9cf299f7a5840a0e672def7702786
      size_bytes: 8026208
      args: []
    toolchain: rustc 1.100.0 (0ef1bc386 2026-11-09)
    build_profile: release
    campaign_stage: exploratory
    confidence_interval: paired-bootstrap-median-95-v1
    stopping_rule: fixed-N-no-optional-stopping-v1
    run_artifact: /Volumes/spud-ext3/agent-scratch/fdu-perf-loop-2026-12-23/results/run-exp-238-v080-macos-baseline-code-graph.json
  results:
    - job: all-units-cache-hit
      start_state: warm
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 19380917.0
          candidate_median: 19380917.0
          control_p95_over_median: 1.28
          candidate_p95_over_median: 1.28
          change_pct: 0.0
          ci95_low_pct: null
          ci95_high_pct: null
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unknown
          noninferiority: unknown
          pairs: 0
        component_ns:
          control_median: 5694021.0
          candidate_median: 5694021.0
          control_p95_over_median: 1.251
          candidate_p95_over_median: 1.251
          change_pct: 0.0
          ci95_low_pct: null
          ci95_high_pct: null
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unknown
          noninferiority: unknown
          pairs: 0
        cpu_ns:
          control_median: 12331500.0
          candidate_median: 12331500.0
          control_p95_over_median: 1.042
          candidate_p95_over_median: 1.042
          change_pct: 0.0
          ci95_low_pct: null
          ci95_high_pct: null
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unknown
          noninferiority: unknown
          pairs: 0
        user_cpu_ns:
          control_median: 9140000.0
          candidate_median: 9140000.0
          control_p95_over_median: 1.053
          candidate_p95_over_median: 1.053
          change_pct: 0.0
          ci95_low_pct: null
          ci95_high_pct: null
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unknown
          noninferiority: unknown
          pairs: 0
        system_cpu_ns:
          control_median: 3027000.0
          candidate_median: 3027000.0
          control_p95_over_median: 1.155
          candidate_p95_over_median: 1.155
          change_pct: 0.0
          ci95_low_pct: null
          ci95_high_pct: null
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unknown
          noninferiority: unknown
          pairs: 0
        blocked_ns:
          control_median: 6723146.0
          candidate_median: 6723146.0
          control_p95_over_median: 1.864
          candidate_p95_over_median: 1.864
          change_pct: 0.0
          ci95_low_pct: null
          ci95_high_pct: null
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unknown
          noninferiority: unknown
          pairs: 0
        peak_rss_bytes:
          control_median: 7045120.0
          candidate_median: 7045120.0
          control_p95_over_median: 1.023
          candidate_p95_over_median: 1.023
          change_pct: 0.0
          ci95_low_pct: null
          ci95_high_pct: null
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unknown
          noninferiority: unknown
          pairs: 0
      qualification: null
    - job: code-sloc
      start_state: cold
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 139425291.5
          candidate_median: 139425291.5
          control_p95_over_median: 1.602
          candidate_p95_over_median: 1.602
          change_pct: 0.0
          ci95_low_pct: null
          ci95_high_pct: null
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unknown
          noninferiority: unknown
          pairs: 0
        component_ns:
          control_median: 117126875.0
          candidate_median: 117126875.0
          control_p95_over_median: 1.711
          candidate_p95_over_median: 1.711
          change_pct: 0.0
          ci95_low_pct: null
          ci95_high_pct: null
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unknown
          noninferiority: unknown
          pairs: 0
        cpu_ns:
          control_median: 391939500.0
          candidate_median: 391939500.0
          control_p95_over_median: 1.051
          candidate_p95_over_median: 1.051
          change_pct: 0.0
          ci95_low_pct: null
          ci95_high_pct: null
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unknown
          noninferiority: unknown
          pairs: 0
        user_cpu_ns:
          control_median: 285879000.0
          candidate_median: 285879000.0
          control_p95_over_median: 1.044
          candidate_p95_over_median: 1.044
          change_pct: 0.0
          ci95_low_pct: null
          ci95_high_pct: null
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unknown
          noninferiority: unknown
          pairs: 0
        system_cpu_ns:
          control_median: 107092500.0
          candidate_median: 107092500.0
          control_p95_over_median: 1.088
          candidate_p95_over_median: 1.088
          change_pct: 0.0
          ci95_low_pct: null
          ci95_high_pct: null
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unknown
          noninferiority: unknown
          pairs: 0
        peak_rss_bytes:
          control_median: 10665984.0
          candidate_median: 10665984.0
          control_p95_over_median: 1.018
          candidate_p95_over_median: 1.018
          change_pct: 0.0
          ci95_low_pct: null
          ci95_high_pct: null
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unknown
          noninferiority: unknown
          pairs: 0
      qualification: null
    - job: content-alternating-units
      start_state: warm
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 21491354.5
          candidate_median: 21491354.5
          control_p95_over_median: 1.231
          candidate_p95_over_median: 1.231
          change_pct: 0.0
          ci95_low_pct: null
          ci95_high_pct: null
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unknown
          noninferiority: unknown
          pairs: 0
        component_ns:
          control_median: 10642437.5
          candidate_median: 10642437.5
          control_p95_over_median: 1.284
          candidate_p95_over_median: 1.284
          change_pct: 0.0
          ci95_low_pct: null
          ci95_high_pct: null
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unknown
          noninferiority: unknown
          pairs: 0
        cpu_ns:
          control_median: 16831500.0
          candidate_median: 16831500.0
          control_p95_over_median: 1.093
          candidate_p95_over_median: 1.093
          change_pct: 0.0
          ci95_low_pct: null
          ci95_high_pct: null
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unknown
          noninferiority: unknown
          pairs: 0
        user_cpu_ns:
          control_median: 13681500.0
          candidate_median: 13681500.0
          control_p95_over_median: 1.062
          candidate_p95_over_median: 1.062
          change_pct: 0.0
          ci95_low_pct: null
          ci95_high_pct: null
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unknown
          noninferiority: unknown
          pairs: 0
        system_cpu_ns:
          control_median: 3313500.0
          candidate_median: 3313500.0
          control_p95_over_median: 1.133
          candidate_p95_over_median: 1.133
          change_pct: 0.0
          ci95_low_pct: null
          ci95_high_pct: null
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unknown
          noninferiority: unknown
          pairs: 0
        blocked_ns:
          control_median: 5218292.0
          candidate_median: 5218292.0
          control_p95_over_median: 1.77
          candidate_p95_over_median: 1.77
          change_pct: 0.0
          ci95_low_pct: null
          ci95_high_pct: null
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unknown
          noninferiority: unknown
          pairs: 0
        peak_rss_bytes:
          control_median: 9486336.0
          candidate_median: 9486336.0
          control_p95_over_median: 1.036
          candidate_p95_over_median: 1.036
          change_pct: 0.0
          ci95_low_pct: null
          ci95_high_pct: null
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unknown
          noninferiority: unknown
          pairs: 0
      qualification: null
    - job: content-basic
      start_state: cold
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 101699770.5
          candidate_median: 101699770.5
          control_p95_over_median: 1.196
          candidate_p95_over_median: 1.196
          change_pct: 0.0
          ci95_low_pct: null
          ci95_high_pct: null
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unknown
          noninferiority: unknown
          pairs: 0
        component_ns:
          control_median: 80742583.0
          candidate_median: 80742583.0
          control_p95_over_median: 1.225
          candidate_p95_over_median: 1.225
          change_pct: 0.0
          ci95_low_pct: null
          ci95_high_pct: null
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unknown
          noninferiority: unknown
          pairs: 0
        cpu_ns:
          control_median: 263976500.0
          candidate_median: 263976500.0
          control_p95_over_median: 1.042
          candidate_p95_over_median: 1.042
          change_pct: 0.0
          ci95_low_pct: null
          ci95_high_pct: null
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unknown
          noninferiority: unknown
          pairs: 0
        user_cpu_ns:
          control_median: 169075500.0
          candidate_median: 169075500.0
          control_p95_over_median: 1.018
          candidate_p95_over_median: 1.018
          change_pct: 0.0
          ci95_low_pct: null
          ci95_high_pct: null
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unknown
          noninferiority: unknown
          pairs: 0
        system_cpu_ns:
          control_median: 91851000.0
          candidate_median: 91851000.0
          control_p95_over_median: 1.143
          candidate_p95_over_median: 1.143
          change_pct: 0.0
          ci95_low_pct: null
          ci95_high_pct: null
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unknown
          noninferiority: unknown
          pairs: 0
        peak_rss_bytes:
          control_median: 10493952.0
          candidate_median: 10493952.0
          control_p95_over_median: 1.023
          candidate_p95_over_median: 1.023
          change_pct: 0.0
          ci95_low_pct: null
          ci95_high_pct: null
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unknown
          noninferiority: unknown
          pairs: 0
      qualification: null
    - job: graph-extract
      start_state: cold
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 1323348542.0
          candidate_median: 1323348542.0
          control_p95_over_median: 1.188
          candidate_p95_over_median: 1.188
          change_pct: 0.0
          ci95_low_pct: null
          ci95_high_pct: null
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unknown
          noninferiority: unknown
          pairs: 0
        component_ns:
          control_median: 1296761021.0
          candidate_median: 1296761021.0
          control_p95_over_median: 1.171
          candidate_p95_over_median: 1.171
          change_pct: 0.0
          ci95_low_pct: null
          ci95_high_pct: null
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unknown
          noninferiority: unknown
          pairs: 0
        cpu_ns:
          control_median: 982774000.0
          candidate_median: 982774000.0
          control_p95_over_median: 1.035
          candidate_p95_over_median: 1.035
          change_pct: 0.0
          ci95_low_pct: null
          ci95_high_pct: null
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unknown
          noninferiority: unknown
          pairs: 0
        user_cpu_ns:
          control_median: 904429000.0
          candidate_median: 904429000.0
          control_p95_over_median: 1.024
          candidate_p95_over_median: 1.024
          change_pct: 0.0
          ci95_low_pct: null
          ci95_high_pct: null
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unknown
          noninferiority: unknown
          pairs: 0
        system_cpu_ns:
          control_median: 82702000.0
          candidate_median: 82702000.0
          control_p95_over_median: 1.13
          candidate_p95_over_median: 1.13
          change_pct: 0.0
          ci95_low_pct: null
          ci95_high_pct: null
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unknown
          noninferiority: unknown
          pairs: 0
        peak_rss_bytes:
          control_median: 51380224.0
          candidate_median: 51380224.0
          control_p95_over_median: 1.01
          candidate_p95_over_median: 1.01
          change_pct: 0.0
          ci95_low_pct: null
          ci95_high_pct: null
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unknown
          noninferiority: unknown
          pairs: 0
      qualification: null
    - job: graph-metadata
      start_state: cold
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 15745396.0
          candidate_median: 15745396.0
          control_p95_over_median: 1.38
          candidate_p95_over_median: 1.38
          change_pct: 0.0
          ci95_low_pct: null
          ci95_high_pct: null
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unknown
          noninferiority: unknown
          pairs: 0
        component_ns:
          control_median: 2321812.5
          candidate_median: 2321812.5
          control_p95_over_median: 1.121
          candidate_p95_over_median: 1.121
          change_pct: 0.0
          ci95_low_pct: null
          ci95_high_pct: null
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unknown
          noninferiority: unknown
          pairs: 0
        cpu_ns:
          control_median: 25704000.0
          candidate_median: 25704000.0
          control_p95_over_median: 1.227
          candidate_p95_over_median: 1.227
          change_pct: 0.0
          ci95_low_pct: null
          ci95_high_pct: null
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unknown
          noninferiority: unknown
          pairs: 0
        user_cpu_ns:
          control_median: 6479500.0
          candidate_median: 6479500.0
          control_p95_over_median: 1.058
          candidate_p95_over_median: 1.058
          change_pct: 0.0
          ci95_low_pct: null
          ci95_high_pct: null
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unknown
          noninferiority: unknown
          pairs: 0
        system_cpu_ns:
          control_median: 19212500.0
          candidate_median: 19212500.0
          control_p95_over_median: 1.285
          candidate_p95_over_median: 1.285
          change_pct: 0.0
          ci95_low_pct: null
          ci95_high_pct: null
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unknown
          noninferiority: unknown
          pairs: 0
        peak_rss_bytes:
          control_median: 5120000.0
          candidate_median: 5120000.0
          control_p95_over_median: 1.018
          candidate_p95_over_median: 1.018
          change_pct: 0.0
          ci95_low_pct: null
          ci95_high_pct: null
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unknown
          noninferiority: unknown
          pairs: 0
      qualification: null
  reference_tools: []
  complexity:
    lines_changed: 0
    new_dependencies: []
    new_unsafe_blocks: 0
    new_failure_modes: []
    notes: ""
  verdict:
    decision: baseline
    primary_job: graph-extract
    primary_metric: wall_ns
    change_pct: null
    reason: "Campaign 3 v0.8.0 M1 baseline across 6 code-structure graph, cold content, and warm alternating-unit jobs on reconstructible fdu-v0.8.0-source (uncontrolled)"
    commit: 110bdf253
    kept: control
---
## Context

Establishes the Campaign 3 `v0.8.0` baseline for multi-language `code-structure` graph
extraction, metadata graph export, cold content analysis, and format-9 per-unit warm
sidecar restores on a reconstructible `fdu-v0.8.0-source` checkout
(`git archive 016c41dde`: 1,567 entries, 1,336 files, 231 directories across Rust,
Python, JS/MJS, Lean, and Markdown).

## Key Findings

- `graph-extract` takes `1,296.8 ms` component (`982.8 ms` CPU) on 379 source files; on
  the larger `cargo-registry-src-frozen` corpus (16,724 source files, 256 MB),
  single-run counters recorded `54.74 s`, 353.2M allocations, and 27.3 GB allocated
  because `write_structure_capture` runs single-threaded, `RustExtractor` spawns an 8
  MiB OS thread per `.rs` file, and `read_verified_source` runs and discards
  `BasicAccumulator`. This anchors Block 3 (`fdu-6dhc`).
- `content-basic` (`80.7 ms` component) and `code-sloc` (`117.1 ms` component) anchor
  Block 2 (`fdu-61hd` / `fdu-xpwv`).
- `all-units-cache-hit` (`5.7 ms` component) and `content-alternating-units` (`10.6 ms`
  component) establish the baseline for Block 4 (`fdu-rv4w` / `fdu-j5jh`).

Measured under `uncontrolled` host load (12 timed trials, 3 warmups, zero invalid
samples, verified immutable across the run).
