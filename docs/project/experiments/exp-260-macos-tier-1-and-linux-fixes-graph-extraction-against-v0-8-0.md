---
title: "macOS: Tier 1 and Linux fixes graph extraction against v0.8.0 on fdu v0.8.0 source"
softschema:
  contract: fdu.performance:Experiment/v1
  schema: experiment.schema.yaml
  envelope: experiment
  status: enforced
experiment:
  id: exp-260
  title: "macOS: Tier 1 and Linux fixes graph extraction against v0.8.0 on fdu v0.8.0 source"
  date: "2026-12-24"
  hypotheses:
    - H209
    - H210
    - H211
  subject:
    tree_label: fdu-v0.8.0-source
    tree_root_id: 87fd3b3fef37e38f5794ed7083085fa2b799bced33a350c9ee49b26f70900dc5
    tree_engine_digest: dd62292bee6fde433572840dbf9715b217ff0046c84f519a328530aa53fdbd3d
    tree_provenance: git archive 016c41dde (fdu v0.8.0 tag) unpacked to a frozen read-only directory on external HFS+ volume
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
    trials: 20
    warmups: 3
    interleaved: true
    control: "v0.8.0 engine (Block 0, 0ea0f9518)"
    candidate: "Stack #505 + #506 (42f3ceb91, engine-identical to f7dbdc803)"
    control_binary:
      name: control
      sha256: 1861c1d878af986c16d60040bd882e7b7d264a2498c0b80a70a9569a581b3bf7
      size_bytes: 8026224
      args: []
    candidate_binary:
      name: candidate
      sha256: 97ab377d36afb428146f6adc2b1e82e4dfbfbec09bd464baf07edffd4673636b
      size_bytes: 8191648
      args: []
    toolchain: rustc 1.100.0 (0ef1bc386 2026-11-09)
    build_profile: release
    campaign_stage: exploratory
    confidence_interval: paired-bootstrap-median-95-v1
    stopping_rule: fixed-N-no-optional-stopping-v1
    run_artifact: docs/project/experiments/evidence/exp-260/run.json.gz
  results:
    - job: graph-extract
      start_state: cold
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 875623291.5
          candidate_median: 201259146.0
          control_p95_over_median: 1.078
          candidate_p95_over_median: 1.157
          change_pct: -76.876
          ci95_low_pct: -77.219
          ci95_high_pct: -76.241
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        component_ns:
          control_median: 860402416.5
          candidate_median: 184977396.0
          control_p95_over_median: 1.08
          candidate_p95_over_median: 1.156
          change_pct: -78.495
          ci95_low_pct: -78.743
          ci95_high_pct: -77.863
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        cpu_ns:
          control_median: 895838000.0
          candidate_median: 1008811000.0
          control_p95_over_median: 1.021
          candidate_p95_over_median: 1.041
          change_pct: 12.455
          ci95_low_pct: 11.205
          ci95_high_pct: 13.7
          significant: false
          passes_acceptance: false
          ci_excludes_zero: true
          direction: regressed
          noninferiority: inferior
          pairs: 20
        user_cpu_ns:
          control_median: 823643500.0
          candidate_median: 905082000.0
          control_p95_over_median: 1.012
          candidate_p95_over_median: 1.047
          change_pct: 10.271
          ci95_low_pct: 9.288
          ci95_high_pct: 11.767
          significant: false
          passes_acceptance: false
          ci_excludes_zero: true
          direction: regressed
          noninferiority: inferior
          pairs: 20
        system_cpu_ns:
          control_median: 72392000.0
          candidate_median: 98987500.0
          control_p95_over_median: 1.057
          candidate_p95_over_median: 1.116
          change_pct: 39.576
          ci95_low_pct: 36.107
          ci95_high_pct: 42.427
          significant: false
          passes_acceptance: false
          ci_excludes_zero: true
          direction: regressed
          noninferiority: inferior
          pairs: 20
        peak_rss_bytes:
          control_median: 50724864.0
          candidate_median: 117850112.0
          control_p95_over_median: 1.022
          candidate_p95_over_median: 1.054
          change_pct: 132.541
          ci95_low_pct: 125.485
          ci95_high_pct: 137.728
          significant: false
          passes_acceptance: false
          ci_excludes_zero: true
          direction: regressed
          noninferiority: inferior
          pairs: 20
      qualification:
        campaign_stage: exploratory
        classification: inferior
        confirmable: false
        major_fault_delta_limit: 0.0
        noninferiority_margin_pct: 3.0
        reasons:
          - "peak_rss_bytes exceeds its +5% regression limit"
          - "minor_faults exceeds its +10% regression limit"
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
          voluntary_context_switches: within-limit
        policy_stable: null
        policy_rule: null
    - job: graph-metadata
      start_state: cold
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 15632354.0
          candidate_median: 15240042.0
          control_p95_over_median: 1.032
          candidate_p95_over_median: 1.02
          change_pct: -2.827
          ci95_low_pct: -4.29
          ci95_high_pct: -2.028
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: noninferior
          pairs: 20
        component_ns:
          control_median: 2327458.5
          candidate_median: 1833979.0
          control_p95_over_median: 1.025
          candidate_p95_over_median: 1.017
          change_pct: -21.227
          ci95_low_pct: -22.054
          ci95_high_pct: -20.59
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        cpu_ns:
          control_median: 40468000.0
          candidate_median: 39884000.0
          control_p95_over_median: 1.059
          candidate_p95_over_median: 1.053
          change_pct: -2.552
          ci95_low_pct: -4.15
          ci95_high_pct: 1.159
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 20
        user_cpu_ns:
          control_median: 8996500.0
          candidate_median: 8063000.0
          control_p95_over_median: 1.022
          candidate_p95_over_median: 1.017
          change_pct: -10.548
          ci95_low_pct: -11.104
          ci95_high_pct: -9.266
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        system_cpu_ns:
          control_median: 31550500.0
          candidate_median: 31758000.0
          control_p95_over_median: 1.066
          candidate_p95_over_median: 1.07
          change_pct: -1.006
          ci95_low_pct: -2.915
          ci95_high_pct: 5.14
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 20
        peak_rss_bytes:
          control_median: 5554176.0
          candidate_median: 5283840.0
          control_p95_over_median: 1.015
          candidate_p95_over_median: 1.014
          change_pct: -5.037
          ci95_low_pct: -5.848
          ci95_high_pct: -4.558
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
      qualification:
        campaign_stage: exploratory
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
    change_pct: -76.876
    reason: "Multi-language graph extraction on fdu v0.8.0 source is 4.35x faster (-76.88%, 875.6 -> 201.3 ms) with 8-worker peak RSS at 112.4 MiB (116.8 MiB CLI) vs v0.8.0 48.4 MiB and graph-metadata -2.83% wall / -5.04% RSS"
    commit: f7dbdc803
    kept: candidate
---
## Context

Final macOS full-stack comparison of `--extract=graph` and `--extract=metadata-graph` on
`fdu-v0.8.0-source` (multi-language screening tree: Rust, Python, JS/TS, Lean 4)
comparing `v0.8.0` (`0ea0f9518` with Campaign 3 structure probe) against Stack `#505`
and `#506` (`42f3ceb91`, engine-identical to `f7dbdc803`).

Measured solo on an Apple M1 Pro (10 logical CPUs, 8 graph workers, Darwin 25.5.0,
battery power, `thermal_pressure=normal`, external HFS+, `uncontrolled` desktop regime,
per-sample `load_1m` 12.9–14.8, start 14.7 / end 12.9): 20 interleaved trials per
variant after 3 discarded warmups, zero invalid samples, zero tree fingerprint drift.

## Results

Medians (`v0.8.0` → candidate), paired median change, and 95% bootstrap interval:

| Job | Wall | Component | CPU (user / sys) | Peak RSS |
| --- | --- | --- | --- | --- |
| `graph-extract` | 875.6 → 201.3 ms, −76.88% [−77.22%, −76.24%] | 860.4 → 185.0 ms, −78.50% | 895.8 → 1008.8 ms, +12.46% (+10.3% / +39.6%) | 48.4 → 112.4 MiB, +132.54% [+125.48%, +137.73%] |
| `graph-metadata` | 15.6 → 15.2 ms, −2.83% [−4.29%, −2.03%] | 2.3 → 1.8 ms, −21.23% | 40.5 → 39.9 ms, −2.55% (−10.5% / −1.0%) | 5.3 → 5.0 MiB, −5.04% [−5.85%, −4.56%] |

## Notes

- Matches Block 3 (`exp-241`, −76.64%) with `#506`’s 8 MiB worker stacks, 128-file / 4
  MiB sliding window, and per-worker parse allowance intact.
- Peak RSS on 10-CPU Apple Silicon (8 extraction workers) is `112.4 MiB` in the probe
  (`116.8 MiB` in CLI `--extract=graph`, vs `48.4` / `52.5 MiB` in single-threaded
  `v0.8.0`), higher than Linux’s 4-worker `87 MiB` because worker count scales with CPUs
  up to 8.
- CLI graph output lines 2..end are byte-for-byte identical to `v0.8.0` (only the random
  per-run capture UUID in header line 1 differs), and all 40/40 Review C finding C1 hang
  runs (`c1_hang_4w` and `c1_hang_8w`) completed without hanging (see
  [macos-cli-shapes.txt](evidence/exp-262/macos-cli-shapes.txt)).
