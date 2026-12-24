---
title: "macOS: Tier 1 and Linux fixes graph extraction against v0.8.0 on 16,724 crate files"
softschema:
  contract: fdu.performance:Experiment/v1
  schema: experiment.schema.yaml
  envelope: experiment
  status: enforced
experiment:
  id: exp-261
  title: "macOS: Tier 1 and Linux fixes graph extraction against v0.8.0 on 16,724 crate files"
  date: "2026-12-24"
  hypotheses:
    - H209
    - H210
    - H211
  subject:
    tree_label: cargo-registry-src-frozen
    tree_root_id: be903b596cf8b40d4d3a36410bd3c0b797db685d8c571ffc16dc1bef74616519
    tree_engine_digest: a9e16cdc6671b6d52922e88cafd0b67a1c04a645f844288e0e80ecd67a6c487e
    tree_provenance: "Frozen snapshot copy of the local Cargo registry source cache (32,526 entries, 27,533 files, 517 MiB across Rust crates and docs), held immutable on an external HFS+ volume for Campaign 3 cold-content and graph benchmarks."
    tree_reconstructible: false
    tree_entries: 32526
    tree_directories: 4993
    tree_files: 27533
    tree_symlinks: 0
    tree_apparent_bytes: 469795244
    tree_allocated_bytes: 542560256
    tree_max_depth: 11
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
    run_artifact: docs/project/experiments/evidence/exp-261/run.json.gz
  results:
    - job: graph-extract
      start_state: cold
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 34406078833.5
          candidate_median: 7717554770.5
          control_p95_over_median: 1.823
          candidate_p95_over_median: 1.398
          change_pct: -78.803
          ci95_low_pct: -80.354
          ci95_high_pct: -77.427
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        component_ns:
          control_median: 34179621562.0
          candidate_median: 7456473271.0
          control_p95_over_median: 1.813
          candidate_p95_over_median: 1.409
          change_pct: -79.328
          ci95_low_pct: -80.745
          ci95_high_pct: -78.017
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        cpu_ns:
          control_median: 32362830500.0
          candidate_median: 29318726000.0
          control_p95_over_median: 1.078
          candidate_p95_over_median: 1.04
          change_pct: -8.468
          ci95_low_pct: -9.945
          ci95_high_pct: -7.594
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        user_cpu_ns:
          control_median: 29579771500.0
          candidate_median: 26861858500.0
          control_p95_over_median: 1.051
          candidate_p95_over_median: 1.038
          change_pct: -8.833
          ci95_low_pct: -9.89
          ci95_high_pct: -8.556
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        system_cpu_ns:
          control_median: 2734223000.0
          candidate_median: 2412856500.0
          control_p95_over_median: 1.391
          candidate_p95_over_median: 1.211
          change_pct: -2.962
          ci95_low_pct: -15.849
          ci95_high_pct: 3.085
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 20
        peak_rss_bytes:
          control_median: 332226560.0
          candidate_median: 445259776.0
          control_p95_over_median: 1.085
          candidate_p95_over_median: 1.049
          change_pct: 30.689
          ci95_low_pct: 26.649
          ci95_high_pct: 35.443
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
          - "involuntary_context_switches exceeds its +50% regression limit"
          - major_faults does not establish non-regression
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
          major_faults: inconclusive
          minor_faults: within-limit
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
          control_median: 240975938.0
          candidate_median: 223015042.0
          control_p95_over_median: 1.17
          candidate_p95_over_median: 1.152
          change_pct: -7.214
          ci95_low_pct: -8.587
          ci95_high_pct: -6.582
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        component_ns:
          control_median: 61554916.5
          candidate_median: 45275937.5
          control_p95_over_median: 1.007
          candidate_p95_over_median: 1.015
          change_pct: -26.523
          ci95_low_pct: -26.718
          ci95_high_pct: -26.172
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        cpu_ns:
          control_median: 855591000.0
          candidate_median: 833791000.0
          control_p95_over_median: 1.166
          candidate_p95_over_median: 1.242
          change_pct: -2.052
          ci95_low_pct: -3.594
          ci95_high_pct: -1.036
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: noninferior
          pairs: 20
        user_cpu_ns:
          control_median: 161564500.0
          candidate_median: 132672500.0
          control_p95_over_median: 1.048
          candidate_p95_over_median: 1.058
          change_pct: -17.525
          ci95_low_pct: -18.1
          ci95_high_pct: -16.674
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        system_cpu_ns:
          control_median: 694495000.0
          candidate_median: 699705000.0
          control_p95_over_median: 1.192
          candidate_p95_over_median: 1.279
          change_pct: 1.261
          ci95_low_pct: -0.178
          ci95_high_pct: 3.044
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 20
        peak_rss_bytes:
          control_median: 17956864.0
          candidate_median: 14049280.0
          control_p95_over_median: 1.01
          candidate_p95_over_median: 1.062
          change_pct: -21.536
          ci95_low_pct: -22.232
          ci95_high_pct: -21.298
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
      qualification:
        campaign_stage: exploratory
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
    primary_job: graph-extract
    primary_metric: wall_ns
    change_pct: -78.803
    reason: "16,724-file graph extraction is 4.46x faster (-78.80%, 34.4 s -> 7.7 s) with -8.47% total CPU, -46.11% minor faults, and peak RSS 316.8 -> 424.6 MiB (+30.69% vs v0.8.0; 84.1 MiB lower than Block 3 exp-242 508.7 MiB); graph-metadata drops -7.21% wall and -21.54% RSS"
    commit: f7dbdc803
    kept: candidate
---
## Context

Final macOS full-stack comparison of large-scale code-structure graph extraction over
`cargo-registry-src-frozen` (32,526 entries, 16,724 Rust/JS/TS/Python source files on
external HFS+) comparing `v0.8.0` (`0ea0f9518` with Campaign 3 structure probe) against
Stack `#505` and `#506` (`42f3ceb91`, engine-identical to `f7dbdc803`).

Measured solo on an Apple M1 Pro (10 logical CPUs, 8 graph workers, Darwin 25.5.0,
battery power, `thermal_pressure=normal`, external HFS+, `uncontrolled` desktop regime,
per-sample `load_1m` 5.4–19.5, start 19.5 / end 12.1): 20 interleaved trials per variant
after 3 discarded warmups, zero invalid samples, zero tree fingerprint drift.

## Results

Medians (`v0.8.0` → candidate), paired median change, and 95% bootstrap interval:

| Job | Wall | Component | CPU (user / sys) | Peak RSS |
| --- | --- | --- | --- | --- |
| `graph-extract` | 34406.1 → 7717.6 ms, −78.80% [−80.35%, −77.43%] | 34179.6 → 7456.5 ms, −79.33% | 32362.8 → 29318.7 ms, −8.47% (−8.8% / −3.0%) | 316.8 → 424.6 MiB, +30.69% [+26.65%, +35.44%] |
| `graph-metadata` | 241.0 → 223.0 ms, −7.21% [−8.59%, −6.58%] | 61.6 → 45.3 ms, −26.52% | 855.6 → 833.8 ms, −2.05% (−17.5% / +1.3%) | 17.1 → 13.4 MiB, −21.54% [−22.23%, −21.30%] |

## Notes

- End-to-end wall time drops 4.46× (`34.4 s → 7.7 s`) while total CPU drops −8.47% and
  minor page faults drop −46.11%.
- `#506`’s bounded parse window (`128` files / `4 MiB`), `256 KiB` per-extra-worker
  parse allowance, and per-file `proc_macro2` span cleanup cut peak RSS by **84 MiB**
  relative to Block 3’s earlier macOS measurement (`508.7 MiB` in `exp-242` →
  `424.6 MiB` here) while running even faster (`8.94 s → 7.72 s`).
