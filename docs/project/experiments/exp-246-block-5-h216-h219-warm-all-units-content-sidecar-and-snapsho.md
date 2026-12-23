---
title: "Block 5 (H216-H219): warm all-units content sidecar and snapshot memory contraction validation (cargo-registry-src-frozen)"
softschema:
  contract: fdu.performance:Experiment/v1
  schema: experiment.schema.yaml
  envelope: experiment
  status: enforced
experiment:
  id: exp-246
  title: "Block 5 (H216-H219): warm all-units content sidecar and snapshot memory contraction validation (cargo-registry-src-frozen)"
  date: "2026-12-23"
  hypotheses:
    - H216
    - H217
    - H218
    - H219
  subject:
    tree_label: cargo-registry-src-frozen
    tree_root_id: be903b596cf8b40d4d3a36410bd3c0b797db685d8c571ffc16dc1bef74616519
    tree_engine_digest: a9e16cdc6671b6d52922e88cafd0b67a1c04a645f844288e0e80ecd67a6c487e
    tree_provenance: "Frozen snapshot of local Cargo registry source crates (32,526 entries, 27,533 files, 0.44 GiB apparent) on external HFS+ volume"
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
    trials: 12
    warmups: 3
    interleaved: true
    control: Block 4 reviewed engine (23dfb6084)
    candidate: Block 5 index memory contraction + compact snapshot loader (a2e154b00)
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
    run_artifact: docs/project/experiments/runs/exp-246/run.json.gz
  results:
    - job: all-units-cache-hit
      start_state: warm
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 227831125.0
          candidate_median: 212826937.0
          control_p95_over_median: 1.024
          candidate_p95_over_median: 1.054
          change_pct: -7.169
          ci95_low_pct: -10.389
          ci95_high_pct: -5.624
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 12
        component_ns:
          control_median: 164082270.5
          candidate_median: 152171854.0
          control_p95_over_median: 1.034
          candidate_p95_over_median: 1.041
          change_pct: -8.478
          ci95_low_pct: -12.038
          ci95_high_pct: -6.462
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 12
        cpu_ns:
          control_median: 217415500.0
          candidate_median: 201781000.0
          control_p95_over_median: 1.008
          candidate_p95_over_median: 1.01
          change_pct: -7.363
          ci95_low_pct: -9.348
          ci95_high_pct: -6.659
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 12
        user_cpu_ns:
          control_median: 202206000.0
          candidate_median: 187347500.0
          control_p95_over_median: 1.012
          candidate_p95_over_median: 1.005
          change_pct: -8.068
          ci95_low_pct: -8.945
          ci95_high_pct: -6.986
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 12
        system_cpu_ns:
          control_median: 15018500.0
          candidate_median: 15097500.0
          control_p95_over_median: 1.093
          candidate_p95_over_median: 1.06
          change_pct: -3.964
          ci95_low_pct: -12.471
          ci95_high_pct: 0.585
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 12
        blocked_ns:
          control_median: 10665896.5
          candidate_median: 11499916.5
          control_p95_over_median: 1.329
          candidate_p95_over_median: 1.505
          change_pct: 7.883
          ci95_low_pct: -23.083
          ci95_high_pct: 30.937
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 12
        peak_rss_bytes:
          control_median: 65896448.0
          candidate_median: 56991744.0
          control_p95_over_median: 1.004
          candidate_p95_over_median: 1.012
          change_pct: -13.59
          ci95_low_pct: -13.777
          ci95_high_pct: -13.165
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
          - "involuntary_context_switches straddles its +50% regression limit"
        resource_limits_pct:
          cpu_ns: 50.0
          involuntary_context_switches: 50.0
          minor_faults: 10.0
          peak_rss_bytes: 5.0
          system_cpu_ns: 75.0
          voluntary_context_switches: 50.0
        resources:
          cpu_ns: within-limit
          involuntary_context_switches: inconclusive
          major_faults: within-limit
          minor_faults: within-limit
          peak_rss_bytes: within-limit
          system_cpu_ns: within-limit
          voluntary_context_switches: inconclusive
        policy_stable: null
        policy_rule: null
    - job: cold-scan-index
      start_state: cold
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 200778375.5
          candidate_median: 199301208.5
          control_p95_over_median: 1.103
          candidate_p95_over_median: 1.06
          change_pct: -0.398
          ci95_low_pct: -4.115
          ci95_high_pct: 2.498
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 12
        component_ns:
          control_median: 144640062.5
          candidate_median: 144690604.0
          control_p95_over_median: 1.134
          candidate_p95_over_median: 1.07
          change_pct: 0.397
          ci95_low_pct: -4.72
          ci95_high_pct: 3.605
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 12
        cpu_ns:
          control_median: 694747000.0
          candidate_median: 683888000.0
          control_p95_over_median: 1.061
          candidate_p95_over_median: 1.04
          change_pct: -3.448
          ci95_low_pct: -7.01
          ci95_high_pct: 1.087
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 12
        user_cpu_ns:
          control_median: 104258500.0
          candidate_median: 96462500.0
          control_p95_over_median: 1.015
          candidate_p95_over_median: 1.02
          change_pct: -7.484
          ci95_low_pct: -9.006
          ci95_high_pct: -7.247
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 12
        system_cpu_ns:
          control_median: 588224000.0
          candidate_median: 586492000.0
          control_p95_over_median: 1.074
          candidate_p95_over_median: 1.049
          change_pct: -2.884
          ci95_low_pct: -7.065
          ci95_high_pct: 2.646
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 12
        peak_rss_bytes:
          control_median: 17203200.0
          candidate_median: 13180928.0
          control_p95_over_median: 1.009
          candidate_p95_over_median: 1.058
          change_pct: -23.253
          ci95_low_pct: -24.089
          ci95_high_pct: -21.775
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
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
    - job: warm-snapshot-load
      start_state: warm
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 169298791.5
          candidate_median: 149676500.5
          control_p95_over_median: 1.033
          candidate_p95_over_median: 1.081
          change_pct: -10.88
          ci95_low_pct: -13.163
          ci95_high_pct: -8.07
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 12
        component_ns:
          control_median: 110074187.5
          candidate_median: 93172958.5
          control_p95_over_median: 1.079
          candidate_p95_over_median: 1.102
          change_pct: -14.773
          ci95_low_pct: -17.83
          ci95_high_pct: -12.809
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 12
        cpu_ns:
          control_median: 160920000.0
          candidate_median: 142410000.0
          control_p95_over_median: 1.011
          candidate_p95_over_median: 1.03
          change_pct: -11.646
          ci95_low_pct: -12.667
          ci95_high_pct: -9.915
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 12
        user_cpu_ns:
          control_median: 155442500.0
          candidate_median: 137746000.0
          control_p95_over_median: 1.005
          candidate_p95_over_median: 1.02
          change_pct: -11.033
          ci95_low_pct: -11.954
          ci95_high_pct: -10.17
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 12
        system_cpu_ns:
          control_median: 5356500.0
          candidate_median: 4575000.0
          control_p95_over_median: 1.288
          candidate_p95_over_median: 1.198
          change_pct: -27.999
          ci95_low_pct: -31.322
          ci95_high_pct: -7.292
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 12
        blocked_ns:
          control_median: 7506791.5
          candidate_median: 7266500.5
          control_p95_over_median: 1.802
          candidate_p95_over_median: 2.087
          change_pct: 4.904
          ci95_low_pct: -26.703
          ci95_high_pct: 47.418
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 12
        peak_rss_bytes:
          control_median: 22462464.0
          candidate_median: 13508608.0
          control_p95_over_median: 1.012
          candidate_p95_over_median: 1.012
          change_pct: -40.006
          ci95_low_pct: -40.501
          ci95_high_pct: -39.469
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
      - Companion validation of commit a2e154b00 over warm content sidecar restore and external HFS+ metadata walks
    notes: Companion run for Block 5 commit a2e154b00 on cargo-registry-src-frozen (shared diff with exp-245; zero new dependencies or unsafe blocks).
  verdict:
    decision: accepted
    primary_job: all-units-cache-hit
    primary_metric: wall_ns
    change_pct: -7.169
    reason: "All-units warm sidecar load improves another -7.17% wall [-10.39%, -5.62%] / -8.48% component / -13.59% peak RSS (62.8 to 54.4 MiB) on top of Block 4; warm-snapshot-load wall -10.88% / peak RSS -40.01% (21.4 to 12.9 MiB); cold-scan-index peak RSS -23.25% / user CPU -7.48% with noninferior wall (-0.40%) and exact digests across all 72 timed samples."
    commit: a2e154b00
    kept: candidate
---
## What the profile suggested

Warm content-sidecar runs (`all-units-cache-hit`) begin by deserializing the metadata
snapshot into `Index` before restoring and joining per-unit content sidecars.
Block 5’s `Index` memory contraction and compact bottom-up snapshot loader
(`H216`–`H219`) therefore directly accelerate warm content opens and shrink their peak
RSS on top of Block 4’s sidecar wins (`exp-243`).

## What changed

Companion validation of Block 5 (`H216`–`H219`) on `cargo-registry-src-frozen` (32,526
entries, 4,993 directories, 27,533 files on external HFS+) measuring
`all-units-cache-hit`, `warm-snapshot-load`, and `cold-scan-index` against the reviewed
Block 4 control (`23dfb6084`).

## Paired results and interpretation

72/72 valid timed samples (12 interleaved pairs, 3 warmups, zero invalid samples, zero
tree mutations, bit-identical `engine_digest` and `content.digest` across all three
jobs):

- **`all-units-cache-hit` (primary):** wall **`227.8 → 212.8 ms` (−7.17%
  [−10.39%, −5.62%], ACCEPT)**, component **`164.1 → 152.2 ms` (−8.48%
  [−12.04%, −6.46%])**, peak RSS **`62.8 → 54.4 MiB` (−13.59% [−13.78%, −13.16%])**,
  minor faults −12.88%, user CPU −8.07%. Stacked on Block 4 (`67.0 → 62.8 MiB`), warm
  `--analyze all` peak RSS has fallen by 18.8% overall.
- **`warm-snapshot-load`:** wall **`169.3 → 149.7 ms` (−10.88% [−13.16%, −8.07%],
  ACCEPT)**, component **`110.1 → 93.2 ms` (−14.77% [−17.83%, −12.81%])**, peak RSS
  **`21.4 → 12.9 MiB` (−40.01% [−40.50%, −39.47%])**, minor faults −34.52%, system CPU
  −28.00%.
- **`cold-scan-index` (guardrail):** peak RSS **`16.4 → 12.6 MiB` (−23.25%
  [−24.09%, −21.77%])**, minor faults −8.91%, user CPU **`−7.48%` [−9.01%, −7.25%]**,
  wall −0.40% [−4.12%, +2.50%] (noninferior; adaptive qualification `NONINFERIOR`),
  component +0.40% [−4.72%, +3.60%].

**Host regime note:** Exploratory run on bare-metal Apple M1 Pro on AC power
(`thermal_pressure: normal`) under heavy shared desktop ambient load
(`cpu_busy_pct: 86.56%`, `load_1m: 19.5 → 17.0`).
