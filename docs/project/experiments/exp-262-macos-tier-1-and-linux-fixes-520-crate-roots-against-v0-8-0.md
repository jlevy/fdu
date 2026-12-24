---
title: "macOS: Tier 1 and Linux fixes 520 crate roots against v0.8.0"
softschema:
  contract: fdu.performance:Experiment/v1
  schema: experiment.schema.yaml
  envelope: experiment
  status: enforced
experiment:
  id: exp-262
  title: "macOS: Tier 1 and Linux fixes 520 crate roots against v0.8.0"
  date: "2026-12-24"
  hypotheses:
    - H222
  subject:
    tree_label: cargo-crates-520-frozen
    tree_root_id: c4c50c270d227afea9da3b9f578add1fd42beb4fcc373a4df7e099b2e7c86b03
    tree_engine_digest: 6e2d357b55a38425ac31f59fee57620df9475ec3058f4bc035e54570cb45c6a6
    tree_provenance: "Frozen copy of 520 Cargo registry crate directories (32,522 child entries, 32,523 including the parent directory; 4,992 directories and 27,531 files, excluding .DS_Store) held immutable on external HFS+ storage; verified unchanged across all 80 timed samples."
    tree_reconstructible: false
    tree_entries: 32523
    tree_directories: 4992
    tree_files: 27531
    tree_symlinks: 0
    tree_apparent_bytes: 469782948
    tree_allocated_bytes: 542543872
    tree_max_depth: 10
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
      sha256: 24e758be8045389dd637e311a94a2a0f92f760b2347515eb658b0aca95eba547
      size_bytes: 4306768
      args:
        - "--child-roots"
    candidate_binary:
      name: candidate
      sha256: fd9d2d67ec6d3aa88577b94f6f1e685b8e424b00736c18766f1595fa7957123a
      size_bytes: 4422592
      args:
        - "--child-roots"
    toolchain: rustc 1.100.0 (0ef1bc386 2026-11-09)
    build_profile: release
    campaign_stage: exploratory
    confidence_interval: paired-bootstrap-median-95-v1
    stopping_rule: fixed-N-no-optional-stopping-v1
    run_artifact: docs/project/experiments/evidence/exp-262/run.json.gz
  results:
    - job: roots-default-tree
      start_state: cold
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 303231750.0
          candidate_median: 162154270.5
          control_p95_over_median: 1.168
          candidate_p95_over_median: 1.049
          change_pct: -46.219
          ci95_low_pct: -47.277
          ci95_high_pct: -45.471
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        component_ns:
          control_median: 297625624.5
          candidate_median: 156575375.0
          control_p95_over_median: 1.171
          candidate_p95_over_median: 1.049
          change_pct: -47.012
          ci95_low_pct: -48.142
          ci95_high_pct: -46.269
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        cpu_ns:
          control_median: 725492000.0
          candidate_median: 760994000.0
          control_p95_over_median: 1.118
          candidate_p95_over_median: 1.038
          change_pct: 4.889
          ci95_low_pct: 0.68
          ci95_high_pct: 5.778
          significant: false
          passes_acceptance: false
          ci_excludes_zero: true
          direction: regressed
          noninferiority: inconclusive
          pairs: 20
        user_cpu_ns:
          control_median: 105558500.0
          candidate_median: 62089000.0
          control_p95_over_median: 1.037
          candidate_p95_over_median: 1.04
          change_pct: -40.9
          ci95_low_pct: -41.758
          ci95_high_pct: -40.445
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        system_cpu_ns:
          control_median: 619618500.0
          candidate_median: 699544500.0
          control_p95_over_median: 1.133
          candidate_p95_over_median: 1.037
          change_pct: 12.594
          ci95_low_pct: 7.711
          ci95_high_pct: 13.772
          significant: false
          passes_acceptance: false
          ci_excludes_zero: true
          direction: regressed
          noninferiority: inferior
          pairs: 20
        peak_rss_bytes:
          control_median: 19587072.0
          candidate_median: 17514496.0
          control_p95_over_median: 1.032
          candidate_p95_over_median: 1.025
          change_pct: -10.623
          ci95_low_pct: -11.864
          ci95_high_pct: -8.829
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
    - job: roots-summary
      start_state: cold
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 292690249.5
          candidate_median: 158283250.0
          control_p95_over_median: 1.136
          candidate_p95_over_median: 1.255
          change_pct: -45.592
          ci95_low_pct: -46.745
          ci95_high_pct: -43.821
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        component_ns:
          control_median: 287320520.5
          candidate_median: 152978729.0
          control_p95_over_median: 1.138
          candidate_p95_over_median: 1.267
          change_pct: -46.446
          ci95_low_pct: -47.609
          ci95_high_pct: -44.81
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        cpu_ns:
          control_median: 707912000.0
          candidate_median: 756933500.0
          control_p95_over_median: 1.121
          candidate_p95_over_median: 1.229
          change_pct: 7.823
          ci95_low_pct: 5.702
          ci95_high_pct: 9.82
          significant: false
          passes_acceptance: false
          ci_excludes_zero: true
          direction: regressed
          noninferiority: inferior
          pairs: 20
        user_cpu_ns:
          control_median: 92457500.0
          candidate_median: 50417500.0
          control_p95_over_median: 1.013
          candidate_p95_over_median: 1.034
          change_pct: -45.672
          ci95_low_pct: -45.938
          ci95_high_pct: -45.341
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 20
        system_cpu_ns:
          control_median: 615255500.0
          candidate_median: 706358000.0
          control_p95_over_median: 1.139
          candidate_p95_over_median: 1.244
          change_pct: 15.916
          ci95_low_pct: 13.557
          ci95_high_pct: 18.29
          significant: false
          passes_acceptance: false
          ci_excludes_zero: true
          direction: regressed
          noninferiority: inferior
          pairs: 20
        peak_rss_bytes:
          control_median: 10330112.0
          candidate_median: 11182080.0
          control_p95_over_median: 1.013
          candidate_p95_over_median: 1.029
          change_pct: 8.982
          ci95_low_pct: 7.274
          ci95_high_pct: 10.079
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
          peak_rss_bytes: rejected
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
    change_pct: -46.219
    reason: "520 crate roots run 1.87x faster in tree (-46.22%, RSS -10.62%) and 1.85x in summary (-45.59%, RSS +8.98% 9.9 -> 10.7 MiB) under attempt_roots with -40.9%/-45.7% user CPU, +4.89%/+7.82% total CPU, and -84% invol. ctx switches; all 20 companion CLI shapes (1x200k RSS +6.3-7.3 MiB, 1+47 pool worst case +2.3% wall) and 40/40 C1 hang runs pass with exact parity"
    commit: f7dbdc803
    kept: candidate
---
## Context

Final macOS full-stack comparison of multi-root reports over `cargo-crates-520-frozen`
(520 crate roots via `--child-roots`, 32,522 child entries / 32,523 including the parent
directory on external HFS+) comparing `v0.8.0` (`0ea0f9518` behind the Campaign 3 probe)
against Stack `#505` and `#506` (`42f3ceb91`, engine-identical to `f7dbdc803`, using
`attempt_roots` with `POOLED_ROOTS_PER_WORKER = 8`, `POOLED_ROOT_ENTRIES = 256`, and
`POOLED_ROOT_BYTES = 1 MiB`).

Measured solo on an Apple M1 Pro (10 logical CPUs, default `pool_workers = 6` → pooling
starts at 48 roots, Darwin 25.5.0, battery power, `thermal_pressure=normal`,
`uncontrolled` desktop regime, per-sample `load_1m` 11.4–12.0, start 12.0 / end 11.4):
20 interleaved trials per variant (80 timed samples) after 3 discarded warmups, zero
invalid samples, zero tree fingerprint drift.

## Results

Medians (`v0.8.0` → candidate), paired median change, and 95% bootstrap interval:

| Job | Wall | Component | CPU (user / sys) | Peak RSS |
| --- | --- | --- | --- | --- |
| `roots-default-tree` | 303.2 → 162.2 ms, −46.22% [−47.28%, −45.47%] | 297.6 → 156.6 ms, −47.01% | 725.5 → 761.0 ms, +4.89% (−40.9% / +12.6%) | 18.7 → 16.7 MiB, −10.62% [−11.86%, −8.83%] |
| `roots-summary` | 292.7 → 158.3 ms, −45.59% [−46.74%, −43.82%] | 287.3 → 153.0 ms, −46.45% | 707.9 → 756.9 ms, +7.82% (−45.7% / +15.9%) | 9.9 → 10.7 MiB, +8.98% [+7.27%, +10.08%] |

## Notes

- Even with `#506`’s stricter 256-entry per-root cap and give-back stop rule
  (`attempt_roots`), 520 crate roots still run 1.87× faster in tree and 1.85× in summary
  with −40.9% / −45.7% lower user CPU and −84.1% / −84.3% fewer involuntary context
  switches. Total CPU rises +4.89% / +7.82% from concurrent Darwin `sys` time (+12.6% /
  +15.9%), and `roots-summary` RSS rises +0.8 MiB (`9.9 → 10.7 MiB`, while
  `roots-default-tree` drops −2.0 MiB).
- Companion CLI shape checks (20 interleaved shapes, 15 pairs each with 11 pairs on cold
  uneven-roots code analysis, 100% exact parity, plus 40/40 Review C finding C1 hang
  runs) are archived in [macos-cli-shapes.txt](evidence/exp-262/macos-cli-shapes.txt).
  On macOS, the pool’s worst case (`1 tiny + 47 roots × 270 files` at default
  `pool_workers = 6`) costs +2.32% wall (`29.4 → 30.2 ms`, +0.8 ms) and +15.65% CPU,
  matching Linux `E3`; `80 roots × 270 files` all past cap is level/faster (−3.31% wall,
  −7.56% RSS). On a single 200,000-entry flat directory (`1x200k`), wall and CPU drop
  −0.7% to −2.8% while peak RSS rises +6.3–7.3 MiB (+13.48% tree, +25.84% summary,
  +21.51% alone) because `macos_bulk::Reader` doubles `self.entries` and `self.names`
  concurrently before `trim_scratch()` releases them (verified via `FDU_COUNTERS=1`:
  allocations halve `401,293 → 201,298` and cumulative heap drops 28 KB, while 16 KiB
  page faults rise `1,449 → 1,938`; on `4x50k` `--view summary`, peak RSS drops
  −18.75%).
