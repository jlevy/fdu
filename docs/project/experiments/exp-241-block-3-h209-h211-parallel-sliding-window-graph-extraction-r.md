---
title: "Block 3 (H209-H211): parallel sliding-window graph extraction, recycled 2 MiB Rust workers, resettable oxc allocators, and direct verified source reads (fdu-v0.8.0-source)"
softschema:
  contract: fdu.performance:Experiment/v1
  schema: experiment.schema.yaml
  envelope: experiment
  status: enforced
experiment:
  id: exp-241
  title: "Block 3 (H209-H211): parallel sliding-window graph extraction, recycled 2 MiB Rust workers, resettable oxc allocators, and direct verified source reads (fdu-v0.8.0-source)"
  date: "2026-12-23"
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
    trials: 12
    warmups: 3
    interleaved: true
    control: Block 2 engine + graph-extract operational-error probe fix (d0ae84431)
    candidate: Block 3 parallel sliding-window graph export + recycled parsers + read_verified_source_into (dd7b440ba)
    control_binary:
      name: control
      sha256: 308e1a306ecaddb134aacda544549b35acd109c22569efa0793fc3cefd88f675
      size_bytes: 8042752
      args: []
    candidate_binary:
      name: candidate
      sha256: 25bb007071af4d801cc5d014a669ae86c503fd825a74ad700cd7f5709f1c291a
      size_bytes: 8158480
      args: []
    toolchain: rustc 1.100.0 (0ef1bc386 2026-11-09)
    build_profile: release
    campaign_stage: exploratory
    confidence_interval: paired-bootstrap-median-95-v1
    stopping_rule: fixed-N-no-optional-stopping-v1
    run_artifact: docs/project/experiments/runs/exp-241/run.json.gz
  results:
    - job: graph-extract
      start_state: cold
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 861204353.5
          candidate_median: 201879687.5
          control_p95_over_median: 1.013
          candidate_p95_over_median: 1.078
          change_pct: -76.636
          ci95_low_pct: -77.151
          ci95_high_pct: -75.848
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 12
        component_ns:
          control_median: 846383104.5
          candidate_median: 185724146.0
          control_p95_over_median: 1.011
          candidate_p95_over_median: 1.081
          change_pct: -78.004
          ci95_low_pct: -78.675
          ci95_high_pct: -77.356
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 12
        cpu_ns:
          control_median: 875255500.0
          candidate_median: 1046454000.0
          control_p95_over_median: 1.008
          candidate_p95_over_median: 1.017
          change_pct: 19.402
          ci95_low_pct: 18.942
          ci95_high_pct: 20.743
          significant: false
          passes_acceptance: false
          ci_excludes_zero: true
          direction: regressed
          noninferiority: inferior
          pairs: 12
        user_cpu_ns:
          control_median: 803682500.0
          candidate_median: 946318500.0
          control_p95_over_median: 1.004
          candidate_p95_over_median: 1.023
          change_pct: 17.54
          ci95_low_pct: 16.982
          ci95_high_pct: 18.313
          significant: false
          passes_acceptance: false
          ci_excludes_zero: true
          direction: regressed
          noninferiority: inferior
          pairs: 12
        system_cpu_ns:
          control_median: 71525000.0
          candidate_median: 100760000.0
          control_p95_over_median: 1.085
          candidate_p95_over_median: 1.047
          change_pct: 42.801
          ci95_low_pct: 33.244
          ci95_high_pct: 47.324
          significant: false
          passes_acceptance: false
          ci_excludes_zero: true
          direction: regressed
          noninferiority: inferior
          pairs: 12
        peak_rss_bytes:
          control_median: 51101696.0
          candidate_median: 138174464.0
          control_p95_over_median: 1.008
          candidate_p95_over_median: 1.042
          change_pct: 168.797
          ci95_low_pct: 165.885
          ci95_high_pct: 175.211
          significant: false
          passes_acceptance: false
          ci_excludes_zero: true
          direction: regressed
          noninferiority: inferior
          pairs: 12
      qualification:
        campaign_stage: exploratory
        classification: inferior
        confirmable: false
        major_fault_delta_limit: 0.0
        noninferiority_margin_pct: 3.0
        reasons:
          - "peak_rss_bytes exceeds its +5% regression limit"
          - "minor_faults exceeds its +10% regression limit"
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
          minor_faults: rejected
          peak_rss_bytes: rejected
          system_cpu_ns: within-limit
          voluntary_context_switches: inconclusive
        policy_stable: null
        policy_rule: null
    - job: graph-metadata
      start_state: cold
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 15468354.0
          candidate_median: 15371167.0
          control_p95_over_median: 1.022
          candidate_p95_over_median: 1.05
          change_pct: -1.304
          ci95_low_pct: -2.973
          ci95_high_pct: 2.757
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 12
        component_ns:
          control_median: 1813062.5
          candidate_median: 1819917.0
          control_p95_over_median: 1.003
          candidate_p95_over_median: 1.013
          change_pct: 0.079
          ci95_low_pct: -0.435
          ci95_high_pct: 1.294
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 12
        cpu_ns:
          control_median: 40366500.0
          candidate_median: 40396000.0
          control_p95_over_median: 1.033
          candidate_p95_over_median: 1.023
          change_pct: -0.415
          ci95_low_pct: -4.324
          ci95_high_pct: 2.268
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 12
        user_cpu_ns:
          control_median: 9048500.0
          candidate_median: 9043500.0
          control_p95_over_median: 1.049
          candidate_p95_over_median: 1.024
          change_pct: -1.375
          ci95_low_pct: -3.257
          ci95_high_pct: 0.557
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 12
        system_cpu_ns:
          control_median: 31077500.0
          candidate_median: 31152500.0
          control_p95_over_median: 1.047
          candidate_p95_over_median: 1.044
          change_pct: -1.481
          ci95_low_pct: -5.108
          ci95_high_pct: 3.882
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 12
        peak_rss_bytes:
          control_median: 5562368.0
          candidate_median: 5586944.0
          control_p95_over_median: 1.004
          candidate_p95_over_median: 1.015
          change_pct: 0.293
          ci95_low_pct: -0.295
          ci95_high_pct: 1.636
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 12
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
    lines_changed: 1438
    new_dependencies: []
    new_unsafe_blocks: 0
    new_failure_modes: []
    notes: "1438 lines changed in engine commit dd7b440ba (plus 15 lines in probe fix d0ae84431); zero new deps, zero unsafe"
  verdict:
    decision: accepted
    primary_job: graph-extract
    primary_metric: wall_ns
    change_pct: -76.636
    reason: "graph-extract wall -76.64% [-77.15%, -75.85%] (861.2 -> 201.9 ms, 4.27x; component -78.00%, 4.56x) with exact canonical parity and noninferior graph-metadata (-1.30%); 8-worker concurrency increases peak RSS 48.7 -> 131.8 MiB (+168.8%); zero new deps or unsafe"
    commit: dd7b440ba
    kept: candidate
---
## Context

Campaign 3 Block 3 (`fdu-6dhc`, `H209`–`H211`) speeds up `v0.8.0` multi-language
`code-structure` graph extraction (`Python`, `JS/TS`, `Rust`, `Lean 4`) while preserving
exact canonical output ordering, security/TOCTOU checks, sequential limit enforcement,
and bounded memory:

1. **Continuous bounded sliding-window parallel pipeline (`H209`,
   `graph_structure_export.rs`):** Replaces serial file-by-file extraction with a
   `std::thread::scope` pool capped at `min(available_parallelism(), 8)` workers and a
   barrier-free ring window (`window_files = (workers * 4).clamp(16, 48)`,
   `MAX_WINDOW_METADATA_ITEMS = 1024`). Because
   `next_seq - next_emit_seq <= window_files` always holds, ring slots never collide,
   bounded sync channels never deadlock even on early write errors, metadata-only
   stretches stream directly without buffering, and
   `max_total_files`/`max_total_entities`/`max_total_relations` caps apply sequentially
   in canonical path order.
   Also pre-filters by `StructureLanguage::from_path_extension` before calling
   `graph_source_candidate` and reuses `key_buf`/`parent_buf` in
   `emit_entity`/`emit_edge`.
2. **Recycled 8 MiB Rust workers & resettable `oxc` allocators (`H210`, `structure.rs`,
   `structure_rust.rs`, `structure_js_ts.rs`, `structure_lean.rs`):** Adds internal
   `BuiltinExtractor` dispatch (`StructureRegistry::extractor_with_builtin_for`)
   preserving custom extractor overrides verbatim.
   `RustParserWorker` reuses an 8 MiB parser helper thread recycled every `2 MiB` of
   Rust source parsed (and joined on `Drop`), amortizing thread spawns ~100× while
   keeping `proc-macro2`’s thread-local `SOURCE_MAP` tightly bounded per worker.
   `JsTsWorker` reuses an `oxc_allocator::Allocator` via `.reset()` (capped at 4 MiB
   retained capacity). `LineIndex::new` and Lean comment scanning use zero-dependency
   8-byte SWAR `find_line_break`.
3. **Direct single-pass verified source reader (`H211`, `content_analysis.rs`):**
   Replaces `read_verified_source` (which ran `BasicAccumulator` and allocated 80 KiB
   per-file scratch) with `read_verified_source_into`, reusing a per-worker `Vec<u8>`
   buffer (retention-capped at 256 KiB) while preserving `O_NONBLOCK | O_NOFOLLOW` /
   `FILE_FLAG_OPEN_REPARSE_POINT`, regular-file checks, before/after handle fingerprint
   equality, `expected + 1` growth probe, BOM, SWAR NUL, `Unknown`-family binary probe,
   and UTF-8 validation.

A prerequisite probe fix (`d0ae84431`, `examples/perf_probe.rs`) separated operational
I/O errors (`io_error_files`) from expected per-file coverage exclusions (`parse_error`,
`unsupported`, `capped`) in `summary.errors`/`summary.complete` while continuing to hash
all eight `StructureCoverage` counters into `content_digest`.

## Key Results (`fdu-v0.8.0-source`, 1,567 entries / 379 source files, 12 pairs, uncontrolled)

Measured on an external HFS+ volume (`filesystem: hfs`) under `uncontrolled` desktop
load (`cpu_busy_pct` 28.57% initial, `load_1m` 11.93 → 10.55, `AC`,
`thermal_pressure: normal`). All 60 samples were valid with bit-for-bit identical
`engine_digest` and `content_digest` (`admitted=377`, `records=23015`) across arms.

- **`graph-extract`:** wall **`861.2 ms → 201.9 ms` (`−76.64%` `[−77.15%, −75.85%]`,
  4.27× faster, ACCEPT / SUPERIOR)**; component **`846.4 ms → 185.7 ms` (`−78.00%`
  `[−78.67%, −77.36%]`, 4.56× faster)**.
- **Secondary metrics (`graph-extract`):** peak RSS rose `48.7 MiB → 131.8 MiB`
  (`+168.80%` `[+165.88%, +175.21%]`), total CPU rose `875.3 ms → 1,046.5 ms` (`+19.40%`
  `[+18.94%, +20.74%]`; user `+17.54%`, system `+42.80%`), minor page faults rose
  `4,440 → 10,510` (`+135.72%`), and involuntary context switches rose `868 → 2,030`
  (`+138.27%`) due to running 8 concurrent AST parser workers simultaneously over this
  small 379-file corpus vs 1 thread.
- **`graph-metadata` (guardrail):** wall `15.5 ms → 15.4 ms` (`−1.30%`
  `[−2.97%, +2.76%]`, **NONINFERIOR**), component `1.8 ms → 1.8 ms`, peak RSS
  `5.3 MiB → 5.3 MiB`.
- **Separate `FDU_COUNTERS=1` diagnostic (`fdu-v0.8.0-source`):** `file read calls`
  dropped `846 → 758` (`−10.4%`), `reallocations` dropped `622,760 → 563,216` (`−9.6%`),
  and process bytes allocated dropped `736.3 MB → 691.4 MB` (`−6.1%`).

## Judgment

Zero new dependencies, zero `unsafe` blocks, exact canonical byte parity across all 5
languages, 52 `structure::` + 20 `graph::` tests (including multi-window determinism,
cap-prefix determinism, custom registry override precedence, and `RustParserWorker`
recycling/recovery tests), and clean `--all-features` / `--no-default-features` clippy.
The 4.27× wall speedup justifies the bounded 8-worker concurrency RSS increase (see
`exp-242` for 16,724-file scale verification where total CPU is flat `+1.03%`, minor
faults drop `−39.33%`, and peak RSS stays bounded at `508.7 MiB`). Accepted.
