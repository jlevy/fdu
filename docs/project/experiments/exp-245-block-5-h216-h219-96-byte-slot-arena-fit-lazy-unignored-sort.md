---
title: "Block 5 (H216-H219): 96-byte Slot, arena fit, lazy unignored, sorted ExtTallyMap, compact snapshot load, and Q13 dead-serving retirement (rustup-toolchains)"
softschema:
  contract: fdu.performance:Experiment/v1
  schema: experiment.schema.yaml
  envelope: experiment
  status: enforced
experiment:
  id: exp-245
  title: "Block 5 (H216-H219): 96-byte Slot, arena fit, lazy unignored, sorted ExtTallyMap, compact snapshot load, and Q13 dead-serving retirement (rustup-toolchains)"
  date: "2026-12-23"
  hypotheses:
    - H216
    - H217
    - H218
    - H219
  subject:
    tree_label: rustup-toolchains
    tree_root_id: 63a6945ccbafe92ddea2de69e10ac10530c3cbd1ffe8e4fe52ba12236280227b
    tree_engine_digest: 2fe862be9a65f64edddcbb12593707cfbfff789da5b2cb9e0ec8f10f6e744c66
    tree_provenance: "The rustup toolchain store for this machine's installed toolchains. Shape depends on which toolchains and targets are installed, so it is not a recipe another machine can follow to the same tree."
    tree_reconstructible: false
    tree_entries: 78337
    tree_directories: 3523
    tree_files: 74814
    tree_symlinks: 0
    tree_apparent_bytes: 5615843241
    tree_allocated_bytes: 5846114304
    tree_max_depth: 16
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
    control: Block 4 reviewed engine (23dfb6084)
    candidate: Block 5 index memory contraction + compact snapshot loader + Q13 serving cleanup (a2e154b00)
    control_binary:
      name: control
      sha256: c1353faa561c79bcba5c974dd145bdd1537ba7581b8ce03eff3bb836e43df82b
      size_bytes: 4406000
      args: []
    candidate_binary:
      name: candidate
      sha256: 293aa4f79f667b24b58af26612056bc593b6a6081b48c5f2342e7503292185aa
      size_bytes: 4389456
      args: []
    toolchain: rustc 1.100.0 (0ef1bc386 2026-11-09)
    build_profile: release
    campaign_stage: exploratory
    confidence_interval: paired-bootstrap-median-95-v1
    stopping_rule: fixed-N-no-optional-stopping-v1
    run_artifact: docs/project/experiments/runs/exp-245/run.json.gz
  results:
    - job: cold-scan-index
      start_state: cold
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 379783542.0
          candidate_median: 382602166.5
          control_p95_over_median: 1.175
          candidate_p95_over_median: 1.127
          change_pct: -2.899
          ci95_low_pct: -8.878
          ci95_high_pct: 6.182
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 12
        component_ns:
          control_median: 159355375.0
          candidate_median: 166372312.5
          control_p95_over_median: 1.148
          candidate_p95_over_median: 1.101
          change_pct: 4.479
          ci95_low_pct: 0.279
          ci95_high_pct: 8.672
          significant: false
          passes_acceptance: false
          ci_excludes_zero: true
          direction: regressed
          noninferiority: inconclusive
          pairs: 12
        cpu_ns:
          control_median: 760800000.0
          candidate_median: 761115000.0
          control_p95_over_median: 1.037
          candidate_p95_over_median: 1.063
          change_pct: 0.793
          ci95_low_pct: -3.171
          ci95_high_pct: 4.823
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 12
        user_cpu_ns:
          control_median: 192857000.0
          candidate_median: 182452500.0
          control_p95_over_median: 1.015
          candidate_p95_over_median: 1.027
          change_pct: -5.492
          ci95_low_pct: -6.722
          ci95_high_pct: -3.817
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 12
        system_cpu_ns:
          control_median: 567520500.0
          candidate_median: 578081500.0
          control_p95_over_median: 1.051
          candidate_p95_over_median: 1.09
          change_pct: 2.807
          ci95_low_pct: -2.853
          ci95_high_pct: 8.814
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 12
        peak_rss_bytes:
          control_median: 28491776.0
          candidate_median: 23240704.0
          control_p95_over_median: 1.031
          candidate_p95_over_median: 1.012
          change_pct: -19.769
          ci95_low_pct: -21.329
          ci95_high_pct: -16.91
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 12
      qualification:
        campaign_stage: exploratory
        classification: inconclusive
        confirmable: false
        major_fault_delta_limit: 0.0
        noninferiority_margin_pct: 3.0
        reasons:
          - voluntary_context_switches is missing a paired percent interval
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
          voluntary_context_switches: inconclusive
        policy_stable: null
        policy_rule: null
    - job: cold-snapshot-save
      start_state: cold
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 324554250.0
          candidate_median: 323635583.5
          control_p95_over_median: 1.171
          candidate_p95_over_median: 1.094
          change_pct: -0.422
          ci95_low_pct: -4.66
          ci95_high_pct: 4.899
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 12
        component_ns:
          control_median: 25067979.5
          candidate_median: 24433958.0
          control_p95_over_median: 1.156
          candidate_p95_over_median: 1.091
          change_pct: -1.316
          ci95_low_pct: -10.499
          ci95_high_pct: 3.167
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 12
        cpu_ns:
          control_median: 661357000.0
          candidate_median: 643527500.0
          control_p95_over_median: 1.056
          candidate_p95_over_median: 1.062
          change_pct: -4.262
          ci95_low_pct: -6.818
          ci95_high_pct: 3.298
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 12
        user_cpu_ns:
          control_median: 194825500.0
          candidate_median: 182369500.0
          control_p95_over_median: 1.01
          candidate_p95_over_median: 1.013
          change_pct: -6.913
          ci95_low_pct: -7.54
          ci95_high_pct: -4.859
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 12
        system_cpu_ns:
          control_median: 466387000.0
          candidate_median: 460390500.0
          control_p95_over_median: 1.08
          candidate_p95_over_median: 1.082
          change_pct: -3.337
          ci95_low_pct: -6.667
          ci95_high_pct: 7.554
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 12
        peak_rss_bytes:
          control_median: 35389440.0
          candidate_median: 28565504.0
          control_p95_over_median: 1.03
          candidate_p95_over_median: 1.017
          change_pct: -19.57
          ci95_low_pct: -21.306
          ci95_high_pct: -17.716
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 12
      qualification:
        campaign_stage: exploratory
        classification: inconclusive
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
    - job: opened-discovery
      start_state: cold
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 1692805458.5
          candidate_median: 1564430583.5
          control_p95_over_median: 1.145
          candidate_p95_over_median: 1.194
          change_pct: -6.383
          ci95_low_pct: -11.88
          ci95_high_pct: 0.988
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 12
        component_ns:
          control_median: 1241869625.0
          candidate_median: 1063209834.0
          control_p95_over_median: 1.174
          candidate_p95_over_median: 1.294
          change_pct: -14.62
          ci95_low_pct: -20.521
          ci95_high_pct: 4.887
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 12
        cpu_ns:
          control_median: 1519327500.0
          candidate_median: 1426165500.0
          control_p95_over_median: 1.022
          candidate_p95_over_median: 1.052
          change_pct: -5.51
          ci95_low_pct: -7.331
          ci95_high_pct: -2.291
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 12
        user_cpu_ns:
          control_median: 1040738500.0
          candidate_median: 975490500.0
          control_p95_over_median: 1.016
          candidate_p95_over_median: 1.036
          change_pct: -5.726
          ci95_low_pct: -7.326
          ci95_high_pct: -4.41
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 12
        system_cpu_ns:
          control_median: 478155000.0
          candidate_median: 456819500.0
          control_p95_over_median: 1.044
          candidate_p95_over_median: 1.068
          change_pct: -4.359
          ci95_low_pct: -8.012
          ci95_high_pct: 1.535
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 12
        peak_rss_bytes:
          control_median: 109617152.0
          candidate_median: 84320256.0
          control_p95_over_median: 1.011
          candidate_p95_over_median: 1.008
          change_pct: -22.934
          ci95_low_pct: -24.055
          ci95_high_pct: -22.281
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 12
      qualification:
        campaign_stage: exploratory
        classification: inconclusive
        confirmable: false
        major_fault_delta_limit: 0.0
        noninferiority_margin_pct: 3.0
        reasons:
          - voluntary_context_switches is missing a paired percent interval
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
          voluntary_context_switches: inconclusive
        policy_stable: null
        policy_rule: null
    - job: warm-revalidate
      start_state: warm
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 395369687.5
          candidate_median: 356123937.5
          control_p95_over_median: 1.204
          candidate_p95_over_median: 1.081
          change_pct: -10.022
          ci95_low_pct: -21.776
          ci95_high_pct: -4.48
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 12
        component_ns:
          control_median: 167487000.0
          candidate_median: 174101625.0
          control_p95_over_median: 1.274
          candidate_p95_over_median: 1.092
          change_pct: 1.899
          ci95_low_pct: -14.075
          ci95_high_pct: 11.701
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 12
        cpu_ns:
          control_median: 649773500.0
          candidate_median: 614321000.0
          control_p95_over_median: 1.035
          candidate_p95_over_median: 1.042
          change_pct: -5.169
          ci95_low_pct: -7.877
          ci95_high_pct: -3.347
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 12
        user_cpu_ns:
          control_median: 255583000.0
          candidate_median: 218263500.0
          control_p95_over_median: 1.015
          candidate_p95_over_median: 1.012
          change_pct: -14.646
          ci95_low_pct: -15.224
          ci95_high_pct: -14.06
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 12
        system_cpu_ns:
          control_median: 393443500.0
          candidate_median: 397696000.0
          control_p95_over_median: 1.061
          candidate_p95_over_median: 1.058
          change_pct: 0.92
          ci95_low_pct: -2.627
          ci95_high_pct: 3.941
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 12
        peak_rss_bytes:
          control_median: 41730048.0
          candidate_median: 26812416.0
          control_p95_over_median: 1.061
          candidate_p95_over_median: 1.047
          change_pct: -35.844
          ci95_low_pct: -38.992
          ci95_high_pct: -33.761
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 12
      qualification:
        campaign_stage: exploratory
        classification: inconclusive
        confirmable: false
        major_fault_delta_limit: 0.0
        noninferiority_margin_pct: 3.0
        reasons:
          - voluntary_context_switches is missing a paired percent interval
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
          voluntary_context_switches: inconclusive
        policy_stable: null
        policy_rule: null
    - job: warm-snapshot-load
      start_state: warm
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 244086062.5
          candidate_median: 192057521.0
          control_p95_over_median: 1.769
          candidate_p95_over_median: 1.777
          change_pct: -18.726
          ci95_low_pct: -33.457
          ci95_high_pct: -12.07
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 12
        component_ns:
          control_median: 66503354.5
          candidate_median: 20951541.5
          control_p95_over_median: 1.168
          candidate_p95_over_median: 1.452
          change_pct: -69.268
          ci95_low_pct: -71.862
          ci95_high_pct: -64.314
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 12
        cpu_ns:
          control_median: 199978500.0
          candidate_median: 157090500.0
          control_p95_over_median: 1.051
          candidate_p95_over_median: 1.03
          change_pct: -21.863
          ci95_low_pct: -23.847
          ci95_high_pct: -19.878
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 12
        user_cpu_ns:
          control_median: 190580500.0
          candidate_median: 149934500.0
          control_p95_over_median: 1.038
          candidate_p95_over_median: 1.024
          change_pct: -21.257
          ci95_low_pct: -23.105
          ci95_high_pct: -20.05
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 12
        system_cpu_ns:
          control_median: 9503500.0
          candidate_median: 6725500.0
          control_p95_over_median: 1.252
          candidate_p95_over_median: 1.214
          change_pct: -29.802
          ci95_low_pct: -37.672
          ci95_high_pct: -20.336
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 12
        blocked_ns:
          control_median: 45269062.5
          candidate_median: 35043396.0
          control_p95_over_median: 5.05
          candidate_p95_over_median: 5.189
          change_pct: -19.816
          ci95_low_pct: -66.152
          ci95_high_pct: 65.142
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 12
        peak_rss_bytes:
          control_median: 31154176.0
          candidate_median: 16097280.0
          control_p95_over_median: 1.001
          candidate_p95_over_median: 1.005
          change_pct: -48.263
          ci95_low_pct: -48.447
          ci95_high_pct: -48.144
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 12
      qualification:
        campaign_stage: exploratory
        classification: inconclusive
        confirmable: false
        major_fault_delta_limit: 0.0
        noninferiority_margin_pct: 3.0
        reasons:
          - voluntary_context_switches is missing a paired percent interval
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
          voluntary_context_switches: inconclusive
        policy_stable: null
        policy_rule: null
  reference_tools: []
  complexity:
    lines_changed: 1896
    new_dependencies: []
    new_unsafe_blocks: 0
    new_failure_modes:
      - "u32 generation or revision wrap could weaken ABA guards if slots reused wrapped values; mitigated by retiring spent u32::MAX slots and bumping Index::revision_epoch on u32 revision wrap, proven by dedicated unit tests"
      - "Lazy unignored Option<Box<InternedRollUp>> could diverge from eager dual roll-ups across control changes or incremental mutations; mitigated by manual PartialEq, collapse-on-rebuild, and exhaustive unit and differential index tests"
      - "Out-of-order or duplicate snapshot child records could break Sorted child invariants; mitigated by per-insert ordering check, automatic mutable promotion, and fail-closed duplicate refusal"
    notes: "Zero new dependencies and zero new unsafe blocks. Integrates fdu-5d6e (arena fit) and fdu-xp09 (96 B slot) with lazy unignored, sorted ExtTallyMap, compact bottom-up snapshot loading, stack-buffered ext_bucket_with, and Q13 retirement of write-only recent_files and exact_name_by_directory."
  verdict:
    decision: accepted
    primary_job: warm-snapshot-load
    primary_metric: wall_ns
    change_pct: -18.726
    reason: "Decisive wall, component, and peak RSS wins with zero new dependencies or unsafe blocks: warm-snapshot-load wall -18.73% [-33.46%, -12.07%] / component -69.27% (66.5 to 21.0 ms, 3.17x) / peak RSS -48.26% (29.7 to 15.4 MiB); warm-revalidate wall -10.02% / RSS -35.84%; opened-discovery RSS -22.93% (104.5 to 80.4 MiB) / user CPU -5.73%; cold-scan-index RSS -19.77% / user CPU -5.49%, with exact engine and commit digests across all 120 timed samples."
    commit: a2e154b00
    kept: candidate
---
## What the profile suggested

`FDU_COUNTERS=1` profiling on `rustup-toolchains` (78,337 entries, 3,523 directories,
74,814 files) after Block 4 (`23dfb6084`) exposed five dominant retained-memory and
allocation bottlenecks in `Index` and `snapshot::load`:

1. **Arena slot bloat and geometric over-reservation (`H216`, `fdu-5d6e`, `fdu-xp09`):**
   `Slot` was 136 bytes (`Entry` 128 B + `u64` generation, untagged 24-byte
   `Option<EntryId>` parent link, `u64` revision, 8-byte `Option<ExtId>`, 24-byte
   `OsString` name), and detached/opened bulk construction left the arena up to half
   empty.
2. **Duplicate `unignored` roll-ups and temporary per-file `BTreeMap` allocations
   (`H217`):** Every directory held a full 72-byte `unignored: InternedRollUp` (160 B
   per `InternedPartitionRollUp`) plus a second identical `by_ext` `BTreeMap` even when
   zero entries were ignored, and `file_contribution` allocated and cloned two temporary
   `BTreeMap`s on every file insertion (`736,707` upward roll-up merges on
   `snapshot-load`).
3. **`BTreeMap<ExtId, ExtTally>` node churn, duplicate snapshot child names, and
   per-file `ext_bucket` `String`s (`H218`):** Every directory paid ~192–384 B of B-tree
   leaf storage even for 1–3 extensions; `snapshot::load` allocated
   `DirectoryChildren::Mutable(BTreeMap<OsString, EntryId>)` cloning every entry name a
   second time (~89 B/entry) and merged upward on every record; and
   `classify::ext_bucket` heap-allocated one `String` per file (`74,814` allocs) just to
   look up an interned extension ID.
4. **Write-only `ServingIndexes` structures (`H219`, Q13 / `fdu-6wo3`):**
   `opened-discovery` maintained `recent_files` (`BTreeSet<RecentKey>`, ~125 B/entry)
   and `exact_name_by_directory` despite zero readers anywhere in the codebase, cloned
   `FileTypeId` to `String` and `parent` to `PathBuf` on every file insert, and
   duplicated `semantic_by_directory` `unignored` maps when clean.

## What changed

Composite commit integrates the unmerged memory branches (`fdu-5d6e` arena fit,
`fdu-xp09` 96-byte slot) together with lazy `unignored`, sorted `ExtTallyMap`, compact
bottom-up snapshot loading, stack-buffered `ext_bucket_with`, and Q13 dead-serving
retirement across `crates/fdu-core/src/{index.rs,snapshot.rs,opened.rs,classify.rs}`
with **zero new dependencies and zero new `unsafe` blocks**:

- **`H216` (`index.rs`, `opened.rs`, `snapshot.rs`):** Fitted arena capacity
  (`ARENA_HEADROOM_DIVISOR = 32`, `fit_storage` at end of detached build and opened
  discovery, fallible `try_reserve_exact` on snapshot load) plus 96-byte arena `Slot`
  (`EntryId` 8 B with complemented `NonZeroU32` niche so `Option<EntryId>` is 8 B, `u32`
  generation inside `Entry` with spent-slot retirement, `u32` revision +
  `revision_epoch: u64` stamps, 4-byte `PackedExtId`, `Box<OsStr>` name).
- **`H217` (`index.rs`):** Lazy
  `InternedPartitionRollUp.unignored: Option<Box<InternedRollUp>>` (`None` = identical
  to `all`, shrinking `InternedPartitionRollUp` from 160 B to 96 B with manual
  `PartialEq`/`Eq` and bottom-up collapse back to `None` in `rebuild_unignored_rollups`)
  plus zero-allocation `add_file_entry` / `sub_file_entry` / `add_dir_own` /
  `add_nonfile_own` direct roll-up paths.
- **`H218` (`index.rs`, `snapshot.rs`, `classify.rs`):** Sorted contiguous
  `ExtTallyMap(Vec<(ExtId, ExtTally)>)` replacing `BTreeMap<ExtId, ExtTally>` (O(n+m)
  two-pointer merge and in-place zero-alloc unmerge), compact
  `DirectoryChildren::Sorted` bulk snapshot loading (`prepare_for_snapshot_load` +
  `insert_loaded_child_bulk` with O(1) sorted append, automatic mutable promotion on
  out-of-order inputs, duplicate refusal, and single reverse-arena bottom-up
  `finish_snapshot_load`), and stack-buffered 64-byte `ext_bucket_with` avoiding
  per-file `String` allocations.
- **`H219` (`index.rs`, `classify.rs`):** Retired write-only
  `ServingIndexes::{recent_files, exact_name_by_directory, exact_name_ids, exact_names}`
  and unused `TypeRegistry::exact_filenames` per Q13 (`fdu-6wo3`), made
  `InternedSemanticPartitions.unignored` lazy (`Option<BTreeMap<u32, ExtTally>>`),
  borrowed `FileTypeId` directly, and avoided per-file `PathBuf` allocations on existing
  `portable_children` parents.

## Separate `FDU_COUNTERS=1` diagnostic

Outside timed runs on `rustup-toolchains` (78,337 entries):

- `snapshot-load` (with oracle): `component_ns` `116.8 → 20.7 ms`, allocations
  `642,091 → 399,522`, bytes allocated `101.9 → 40.8 MB` (−60.0%), roll-up merges
  `736,707 → 81,858` (−88.9%), page faults `1,787 → 878` (−50.9%). Pure
  `snapshot-load --no-oracle` dropped to `89,694` allocations (`1.14` allocs/entry) and
  `12.1 MB` total bytes allocated (`155 B/entry`) with `848` page faults.
- `opened-discovery`: `component_ns` `3,539.8 → 1,537.8 ms`, allocations
  `2,371,691 → 1,967,572` (−404,119), bytes allocated `1,075.6 → 996.8 MB`, page faults
  `6,582 → 5,022` (−23.7%).

## Paired results and interpretation

120/120 valid timed samples across 5 jobs on `rustup-toolchains` (12 interleaved pairs,
3 warmups, zero invalid samples, zero tree mutations, bit-identical `engine_digest` and
`commit.digest` across all jobs):

- **`warm-snapshot-load` (primary):** wall **`244.1 → 192.1 ms` (−18.73%
  [−33.46%, −12.07%], ACCEPT)**, component **`66.5 → 21.0 ms` (−69.27%
  [−71.86%, −64.31%], 3.17× faster)**, peak RSS **`29.7 → 15.4 MiB` (−48.26%
  [−48.45%, −48.14%])**, minor faults −43.49%, user CPU −21.26%, system CPU −29.80%.
- **`warm-revalidate`:** wall **`395.4 → 356.1 ms` (−10.02% [−21.78%, −4.48%],
  ACCEPT)**, peak RSS **`39.8 → 25.6 MiB` (−35.84%)**, minor faults −30.77%, user CPU
  −14.65%, total CPU −5.17%.
- **`opened-discovery`:** peak RSS **`104.5 → 80.4 MiB` (−22.93% [−24.05%, −22.28%])**,
  minor faults −22.22%, user CPU −5.73%, total CPU −5.51%, involuntary context switches
  −11.94%; component −14.62% / wall −6.38% median (95% wall CI [−11.88%, +0.99%],
  noninferior under heavy ambient load).
- **`cold-scan-index`:** peak RSS **`27.2 → 22.2 MiB` (−19.77%)**, minor faults −17.62%,
  user CPU −5.49% [−6.72%, −3.82%]; wall −2.90% [−8.88%, +6.18%] inconclusive.
  `component_ns` showed +4.48% [+0.28%, +8.67%] alongside +2.81% system CPU under heavy
  ambient load (`load_1m` 26.4); on `cargo-registry-src-frozen` (`exp-246`),
  `cold-scan-index` was flat (wall −0.40% noninferior, component +0.40%, user CPU
  −7.48%, peak RSS −23.25%).
- **`cold-snapshot-save`:** peak RSS **`33.8 → 27.2 MiB` (−19.57%)**, minor faults
  −17.59%, user CPU −6.91%, wall −0.42% inconclusive.

**Host regime note:** Exploratory run on bare-metal Apple M1 Pro on AC power
(`thermal_pressure: normal`) under heavy shared desktop ambient load
(`cpu_busy_pct: 99.5%`, `load_1m: 26.4 → 23.1`). Peak RSS, minor faults, user CPU, and
warm snapshot load/revalidate speedups are large and rock-solid despite ambient load;
quiet Linux validation is queued in Tier 2 (`fdu-8d8o`).
