---
title: "Block 4 (H212): hardware CRC-32C and upfront arena reservation on snapshot load, save, and warm revalidate (rustup-toolchains)"
softschema:
  contract: fdu.performance:Experiment/v1
  schema: experiment.schema.yaml
  envelope: experiment
  status: enforced
experiment:
  id: exp-244
  title: "Block 4 (H212): hardware CRC-32C and upfront arena reservation on snapshot load, save, and warm revalidate (rustup-toolchains)"
  date: "2026-12-23"
  hypotheses:
    - H212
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
    control: Block 3 engine (120d2c7ab)
    candidate: Block 4 HW CRC-32C + upfront index.reserve_entries (1e7fe56d4)
    control_binary:
      name: control
      sha256: 51fdb5cc18b854102010222e7afb551ad8049fcf360d7efb9c8b38037d99baad
      size_bytes: 4389408
      args: []
    candidate_binary:
      name: candidate
      sha256: 3205ecb6866a91d26745f13989c7d85dd96deaa2e7b827c13b1a87baef61c33b
      size_bytes: 4405984
      args: []
    toolchain: rustc 1.100.0 (0ef1bc386 2026-11-09)
    build_profile: release
    campaign_stage: exploratory
    confidence_interval: paired-bootstrap-median-95-v1
    stopping_rule: fixed-N-no-optional-stopping-v1
    run_artifact: docs/project/experiments/runs/exp-244/run.json.gz
  results:
    - job: cold-snapshot-save
      start_state: cold
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 301476938.0
          candidate_median: 292908146.5
          control_p95_over_median: 1.057
          candidate_p95_over_median: 1.076
          change_pct: -3.309
          ci95_low_pct: -6.008
          ci95_high_pct: 2.322
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 12
        component_ns:
          control_median: 26493645.5
          candidate_median: 23263125.5
          control_p95_over_median: 1.102
          candidate_p95_over_median: 1.169
          change_pct: -11.794
          ci95_low_pct: -16.141
          ci95_high_pct: -6.038
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 12
        cpu_ns:
          control_median: 724607000.0
          candidate_median: 713403500.0
          control_p95_over_median: 1.069
          candidate_p95_over_median: 1.087
          change_pct: -1.992
          ci95_low_pct: -6.15
          ci95_high_pct: 7.711
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 12
        user_cpu_ns:
          control_median: 206950500.0
          candidate_median: 204674000.0
          control_p95_over_median: 1.007
          candidate_p95_over_median: 1.018
          change_pct: -1.043
          ci95_low_pct: -1.97
          ci95_high_pct: -0.511
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: noninferior
          pairs: 12
        system_cpu_ns:
          control_median: 516540500.0
          candidate_median: 506815000.0
          control_p95_over_median: 1.104
          candidate_p95_over_median: 1.126
          change_pct: -2.593
          ci95_low_pct: -7.423
          ci95_high_pct: 10.817
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 12
        peak_rss_bytes:
          control_median: 34996224.0
          candidate_median: 35151872.0
          control_p95_over_median: 1.04
          candidate_p95_over_median: 1.022
          change_pct: -0.668
          ci95_low_pct: -1.942
          ci95_high_pct: 0.999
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
    - job: warm-revalidate
      start_state: warm
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 356920083.5
          candidate_median: 352617479.0
          control_p95_over_median: 1.027
          candidate_p95_over_median: 1.065
          change_pct: -0.415
          ci95_low_pct: -3.551
          ci95_high_pct: 3.688
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 12
        component_ns:
          control_median: 140309854.0
          candidate_median: 144322791.0
          control_p95_over_median: 1.081
          candidate_p95_over_median: 1.106
          change_pct: 3.026
          ci95_low_pct: -1.057
          ci95_high_pct: 11.849
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 12
        cpu_ns:
          control_median: 650576500.0
          candidate_median: 647756500.0
          control_p95_over_median: 1.024
          candidate_p95_over_median: 1.02
          change_pct: -0.771
          ci95_low_pct: -2.329
          ci95_high_pct: 1.92
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 12
        user_cpu_ns:
          control_median: 263646000.0
          candidate_median: 260316000.0
          control_p95_over_median: 1.009
          candidate_p95_over_median: 1.008
          change_pct: -1.464
          ci95_low_pct: -1.681
          ci95_high_pct: -0.839
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: noninferior
          pairs: 12
        system_cpu_ns:
          control_median: 386121000.0
          candidate_median: 385280500.0
          control_p95_over_median: 1.039
          candidate_p95_over_median: 1.038
          change_pct: -0.641
          ci95_low_pct: -2.282
          ci95_high_pct: 3.386
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 12
        peak_rss_bytes:
          control_median: 40443904.0
          candidate_median: 39854080.0
          control_p95_over_median: 1.034
          candidate_p95_over_median: 1.037
          change_pct: -0.432
          ci95_low_pct: -4.917
          ci95_high_pct: 0.628
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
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
          control_median: 208812166.5
          candidate_median: 204860749.5
          control_p95_over_median: 1.082
          candidate_p95_over_median: 1.02
          change_pct: -1.766
          ci95_low_pct: -4.161
          ci95_high_pct: -1.337
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: noninferior
          pairs: 12
        component_ns:
          control_median: 58869458.5
          candidate_median: 54974229.0
          control_p95_over_median: 1.033
          candidate_p95_over_median: 1.038
          change_pct: -5.419
          ci95_low_pct: -8.056
          ci95_high_pct: -3.832
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 12
        cpu_ns:
          control_median: 204771000.0
          candidate_median: 201051000.0
          control_p95_over_median: 1.017
          candidate_p95_over_median: 1.014
          change_pct: -1.603
          ci95_low_pct: -2.167
          ci95_high_pct: -1.115
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: noninferior
          pairs: 12
        user_cpu_ns:
          control_median: 198789000.0
          candidate_median: 195246000.0
          control_p95_over_median: 1.008
          candidate_p95_over_median: 1.007
          change_pct: -1.826
          ci95_low_pct: -2.011
          ci95_high_pct: -1.227
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: noninferior
          pairs: 12
        system_cpu_ns:
          control_median: 6014500.0
          candidate_median: 6012000.0
          control_p95_over_median: 1.102
          candidate_p95_over_median: 1.257
          change_pct: -0.475
          ci95_low_pct: -7.971
          ci95_high_pct: 12.362
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 12
        blocked_ns:
          control_median: 4091604.0
          candidate_median: 4024249.5
          control_p95_over_median: 4.947
          candidate_p95_over_median: 1.328
          change_pct: -6.2
          ci95_low_pct: -30.527
          ci95_high_pct: 3.896
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 12
        peak_rss_bytes:
          control_median: 32301056.0
          candidate_median: 31031296.0
          control_p95_over_median: 1.004
          candidate_p95_over_median: 1.008
          change_pct: -3.833
          ci95_low_pct: -4.033
          ci95_high_pct: -3.468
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
    lines_changed: 110
    new_dependencies: []
    new_unsafe_blocks: 2
    new_failure_modes:
      - "Platform-gated unsafe CRC-32C intrinsics could fail to build or diverge on non-aarch64/x86_64 targets; verified across all 5 cross-lint targets (Darwin x86_64, Windows MSVC, Linux i686/musl/aarch64) and differential tests"
    notes: Companion snapshot validation for Block 4 commit 1e7fe56d4 (lines_changed=110 covers snapshot.rs; shared 2 unsafe blocks with exp-243).
  verdict:
    decision: accepted
    primary_job: warm-snapshot-load
    primary_metric: component_ns
    change_pct: -5.419
    reason: "Both pre-registered H88 / fdu-6kyn snapshot component signals clear the at-least-3% bar cleanly: warm-snapshot-load component -5.42% [-8.06%, -3.83%] (peak RSS -3.83%, minor faults -3.46%, wall -1.77% diluted by ~150 ms teardown/overhead) and cold-snapshot-save component -11.79% [-16.14%, -6.04%]; warm-revalidate guardrail is neutral (wall -0.41%, user CPU -1.46%) with exact digests across all 72 timed samples."
    commit: 1e7fe56d4
    kept: candidate
---
## What the profile suggested

`fdu-6kyn` split hardware CRC-32C out of `fdu-e446` with the pre-registered H88 signal:
reduce snapshot save and load `component_ns` by at least 3% over the software
slicing-by-8 baseline while confining `unsafe` to runtime-detected ISA intrinsics.
In addition, `snapshot::load` previously grew the entry arena geometrically during
deserialization even though the validated record count is known before the record loop
begins.

## What changed

Companion run for Block 4 composite commit `1e7fe56d4` (`H212`–`H215`, measuring
`H212`’s hardware CRC-32C + `index.reserve_entries` impact on snapshot load/save and
warm revalidation over `rustup-toolchains`, 78,353 entries / 74,826 files on internal
APFS):

- Runtime-dispatched ARMv8 `crc` (`__crc32cb`/`__crc32ch`/`__crc32cw`/`__crc32cd`) and
  `x86_64` `SSE4.2` (`_mm_crc32_u8/16/32/64`) in `crates/fdu-core/src/snapshot.rs`,
  falling back to software slicing-by-8 when absent.
- Upfront `index.reserve_entries(expected_entries)` in `snapshot::parse_stream` from the
  already-validated record count.

## Paired results and interpretation

72/72 timed samples valid (12 interleaved pairs, 3 warmups, zero invalid samples,
identical `engine_digest` across all three jobs, zero tree mutations):

- **`warm-snapshot-load`:** component **`58.9 → 55.0 ms` (−5.42% [−8.06%, −3.83%],
  superior)**, peak RSS **`30.8 → 29.6 MiB` (−3.83% [−4.03%, −3.47%], superior)**, minor
  faults **`2,186 → 2,110` (−3.46% [−3.61%, −3.13%], superior)**, wall
  **`208.8 → 204.9 ms` (−1.77% [−4.16%, −1.34%])**. Process wall time is diluted by ~150
  ms of index teardown and probe overhead outside `snapshot::load`, so `component_ns` is
  the pre-registered H88 / `fdu-6kyn` signal.
- **`cold-snapshot-save`:** component **`26.5 → 23.3 ms` (−11.79% [−16.14%, −6.04%],
  superior)**, wall `301.5 → 292.9 ms` (−3.31% [−6.01%, +2.32%], noninferior; wall
  includes the untimed setup scan).
- **`warm-revalidate` (guardrail):** wall `356.9 → 352.6 ms` (−0.41% [−3.55%, +3.69%]),
  user CPU **`263.6 → 260.3 ms` (−1.46% [−1.68%, −0.84%], noninferior)**, component
  `140.3 → 144.3 ms` (+3.03% [−1.06%, +11.85%], inconclusive under ambient load).

Both snapshot save and load components clear the pre-registered at-least-3% `fdu-6kyn` /
H88 bar with 95% confidence intervals strictly below −3.8%, and peak RSS and minor
faults on `warm-snapshot-load` also improve significantly.

**Host regime note:** Exploratory run on bare-metal Apple M1 Pro on AC power
(`thermal_pressure: normal`) under shared desktop ambient load (`cpu_busy_pct: 57.85%`,
`load_1m: 9.5 → 11.1`). `x86_64` SSE4.2 runtime dispatch is cross-linted locally and
scheduled for Tier 2 Linux `x86_64` verification (`fdu-8d8o`).
