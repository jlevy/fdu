---
title: "Campaign 3 v0.8.0 macOS baseline on rustup-toolchains (walk, snapshot, render, type-mix)"
softschema:
  contract: fdu.performance:Experiment/v1
  schema: experiment.schema.yaml
  envelope: experiment
  status: enforced
experiment:
  id: exp-237
  title: "Campaign 3 v0.8.0 macOS baseline on rustup-toolchains (walk, snapshot, render, type-mix)"
  date: "2026-12-23"
  hypotheses: []
  subject:
    tree_label: rustup-toolchains
    tree_root_id: 36ce9b22af9a6164721fc2d04580d7da220ffb0de00e0a1c0cac4fd9e9cc21b6
    tree_engine_digest: c22aa6aa23c50227807c25a67fb3b48418cfab1448eb904801a0331e3a78f6e8
    tree_provenance: "The rustup toolchain store for this machine's installed toolchains. Shape depends on which toolchains and targets are installed, so it is not a recipe another machine can follow to the same tree."
    tree_reconstructible: false
    tree_entries: 78353
    tree_directories: 3527
    tree_files: 74826
    tree_symlinks: 0
    tree_apparent_bytes: 5615849687
    tree_allocated_bytes: 5846167552
    tree_max_depth: 17
    tree_mutated_during_run: false
    host_cpu: Apple M1 Pro
    host_arch: arm64
    host_cores: 10
    host_performance_cores: 8
    host_efficiency_cores: 2
    host_memory_bytes: 34359738368
    host_system: Darwin 25.5.0
    filesystem: apfs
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
    run_artifact: /Volumes/spud-ext3/agent-scratch/fdu-perf-loop-2026-12-23/results/run-exp-237-v080-macos-baseline-rustup.json
  results:
    - job: cold-scan-index
      start_state: cold
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 772363063.0
          candidate_median: 772363063.0
          control_p95_over_median: 1.263
          candidate_p95_over_median: 1.263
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
          control_median: 141005687.5
          candidate_median: 141005687.5
          control_p95_over_median: 1.364
          candidate_p95_over_median: 1.364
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
          control_median: 665964500.0
          candidate_median: 665964500.0
          control_p95_over_median: 1.041
          candidate_p95_over_median: 1.041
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
          control_median: 202906500.0
          candidate_median: 202906500.0
          control_p95_over_median: 1.039
          candidate_p95_over_median: 1.039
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
          control_median: 460392500.0
          candidate_median: 460392500.0
          control_p95_over_median: 1.061
          candidate_p95_over_median: 1.061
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
          control_median: 28532736.0
          candidate_median: 28532736.0
          control_p95_over_median: 1.029
          candidate_p95_over_median: 1.029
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
    - job: cold-snapshot-save
      start_state: cold
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 758813041.5
          candidate_median: 758813041.5
          control_p95_over_median: 1.17
          candidate_p95_over_median: 1.17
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
          control_median: 42590521.0
          candidate_median: 42590521.0
          control_p95_over_median: 1.672
          candidate_p95_over_median: 1.672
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
          control_median: 666566000.0
          candidate_median: 666566000.0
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
        user_cpu_ns:
          control_median: 210515000.0
          candidate_median: 210515000.0
          control_p95_over_median: 1.033
          candidate_p95_over_median: 1.033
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
          control_median: 455135500.0
          candidate_median: 455135500.0
          control_p95_over_median: 1.095
          candidate_p95_over_median: 1.095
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
          control_median: 37519360.0
          candidate_median: 37519360.0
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
      qualification: null
    - job: default-tree
      start_state: warm
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 170841145.5
          candidate_median: 170841145.5
          control_p95_over_median: 1.258
          candidate_p95_over_median: 1.258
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
          control_median: 153828854.0
          candidate_median: 153828854.0
          control_p95_over_median: 1.331
          candidate_p95_over_median: 1.331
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
          control_median: 451729500.0
          candidate_median: 451729500.0
          control_p95_over_median: 1.047
          candidate_p95_over_median: 1.047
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
          control_median: 39871500.0
          candidate_median: 39871500.0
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
          control_median: 412570500.0
          candidate_median: 412570500.0
          control_p95_over_median: 1.045
          candidate_p95_over_median: 1.045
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
          control_median: 13860864.0
          candidate_median: 13860864.0
          control_p95_over_median: 1.052
          candidate_p95_over_median: 1.052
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
    - job: render-json
      start_state: cold
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 1082355104.5
          candidate_median: 1082355104.5
          control_p95_over_median: 1.052
          candidate_p95_over_median: 1.052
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
          control_median: 282710583.0
          candidate_median: 282710583.0
          control_p95_over_median: 1.21
          candidate_p95_over_median: 1.21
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
          control_median: 1167734000.0
          candidate_median: 1167734000.0
          control_p95_over_median: 1.027
          candidate_p95_over_median: 1.027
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
          control_median: 633835500.0
          candidate_median: 633835500.0
          control_p95_over_median: 1.011
          candidate_p95_over_median: 1.011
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
          control_median: 534509500.0
          candidate_median: 534509500.0
          control_p95_over_median: 1.048
          candidate_p95_over_median: 1.048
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
          control_median: 138862592.0
          candidate_median: 138862592.0
          control_p95_over_median: 1.007
          candidate_p95_over_median: 1.007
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
    - job: render-long
      start_state: cold
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 1206015625.0
          candidate_median: 1206015625.0
          control_p95_over_median: 1.274
          candidate_p95_over_median: 1.274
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
          control_median: 412609271.0
          candidate_median: 412609271.0
          control_p95_over_median: 1.261
          candidate_p95_over_median: 1.261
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
          control_median: 1242518500.0
          candidate_median: 1242518500.0
          control_p95_over_median: 1.034
          candidate_p95_over_median: 1.034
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
          control_median: 695372500.0
          candidate_median: 695372500.0
          control_p95_over_median: 1.008
          candidate_p95_over_median: 1.008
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
          control_median: 549615500.0
          candidate_median: 549615500.0
          control_p95_over_median: 1.061
          candidate_p95_over_median: 1.061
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
          control_median: 138690560.0
          candidate_median: 138690560.0
          control_p95_over_median: 1.009
          candidate_p95_over_median: 1.009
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
    - job: render-paths
      start_state: cold
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 2061589208.5
          candidate_median: 2061589208.5
          control_p95_over_median: 1.246
          candidate_p95_over_median: 1.246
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
          control_median: 653201187.5
          candidate_median: 653201187.5
          control_p95_over_median: 1.35
          candidate_p95_over_median: 1.35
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
          control_median: 1161029000.0
          candidate_median: 1161029000.0
          control_p95_over_median: 1.054
          candidate_p95_over_median: 1.054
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
          control_median: 683481000.0
          candidate_median: 683481000.0
          control_p95_over_median: 1.008
          candidate_p95_over_median: 1.008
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
          control_median: 473446000.0
          candidate_median: 473446000.0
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
          control_median: 138608640.0
          candidate_median: 138608640.0
          control_p95_over_median: 1.013
          candidate_p95_over_median: 1.013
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
    - job: render-yaml
      start_state: cold
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 1278792833.5
          candidate_median: 1278792833.5
          control_p95_over_median: 1.141
          candidate_p95_over_median: 1.141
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
          control_median: 347258062.5
          candidate_median: 347258062.5
          control_p95_over_median: 1.297
          candidate_p95_over_median: 1.297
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
          control_median: 1161293500.0
          candidate_median: 1161293500.0
          control_p95_over_median: 1.034
          candidate_p95_over_median: 1.034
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
          control_median: 653603000.0
          candidate_median: 653603000.0
          control_p95_over_median: 1.019
          candidate_p95_over_median: 1.019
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
          control_median: 511948000.0
          candidate_median: 511948000.0
          control_p95_over_median: 1.091
          candidate_p95_over_median: 1.091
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
          control_median: 139395072.0
          candidate_median: 139395072.0
          control_p95_over_median: 1.006
          candidate_p95_over_median: 1.006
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
    - job: row-measures-type-mix
      start_state: cold
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 584050812.5
          candidate_median: 584050812.5
          control_p95_over_median: 1.175
          candidate_p95_over_median: 1.175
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
          control_median: 146244042.0
          candidate_median: 146244042.0
          control_p95_over_median: 1.48
          candidate_p95_over_median: 1.48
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
          control_median: 833599000.0
          candidate_median: 833599000.0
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
        user_cpu_ns:
          control_median: 321312000.0
          candidate_median: 321312000.0
          control_p95_over_median: 1.008
          candidate_p95_over_median: 1.008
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
          control_median: 512920500.0
          candidate_median: 512920500.0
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
        peak_rss_bytes:
          control_median: 55918592.0
          candidate_median: 55918592.0
          control_p95_over_median: 1.019
          candidate_p95_over_median: 1.019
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
    - job: warm-snapshot-load
      start_state: warm
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 621680938.0
          candidate_median: 621680938.0
          control_p95_over_median: 1.154
          candidate_p95_over_median: 1.154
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
          control_median: 75915812.0
          candidate_median: 75915812.0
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
        cpu_ns:
          control_median: 225770500.0
          candidate_median: 225770500.0
          control_p95_over_median: 1.019
          candidate_p95_over_median: 1.019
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
          control_median: 216577500.0
          candidate_median: 216577500.0
          control_p95_over_median: 1.008
          candidate_p95_over_median: 1.008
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
          control_median: 9530000.0
          candidate_median: 9530000.0
          control_p95_over_median: 1.275
          candidate_p95_over_median: 1.275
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
          control_median: 395910438.0
          candidate_median: 395910438.0
          control_p95_over_median: 1.232
          candidate_p95_over_median: 1.232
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
          control_median: 32423936.0
          candidate_median: 32423936.0
          control_p95_over_median: 1.002
          candidate_p95_over_median: 1.002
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
    primary_job: default-tree
    primary_metric: wall_ns
    change_pct: null
    reason: "Campaign 3 v0.8.0 M1 baseline across 9 metadata, snapshot, render, and type-mix jobs on 78k rustup-toolchains (uncontrolled)"
    commit: 110bdf253
    kept: control
---
## Context

Establishes the Campaign 3 `v0.8.0` baseline on Apple M1 Pro (macOS / APFS) against the
nominated deciding-scale `rustup-toolchains` tree (78,353 entries, 74,826 files, 3,527
directories, 5.23 GiB apparent) using the `perf_probe` binary built with
`--features structure` at `110bdf253` (engine identical to `v0.8.0` / `016c41dde`).

## Key Findings

- `render-paths` (`653.2 ms` component, `683.5 ms` user CPU) is 2.3x slower than pretty
  `render-json` (`282.7 ms` component) because `flat_path` allocates a heap `Vec<char>`
  for every character of every path.
- `render-long` (`412.6 ms` component) and `render-yaml` (`347.3 ms` component, with
  `is_plain_safe` allocating a lowercase `String` per scalar) carry large serialization
  headroom targeted in Block 1 (`fdu-xgyv`).
- `warm-snapshot-load` (`75.9 ms` component, `216.6 ms` user CPU) and
  `cold-snapshot-save` (`42.6 ms` component) establish the baseline for Block 1 snapshot
  buffering/CRC inversion and Block 4 hardware CRC-32C (`fdu-6kyn`).
- `row-measures-type-mix` establishes the `v0.8.0` baseline for Block 6 (`fdu-izwj`).

Measured under `uncontrolled` host load on the shared desktop (12 timed trials, 3
warmups, zero invalid samples, verified immutable across the run).
