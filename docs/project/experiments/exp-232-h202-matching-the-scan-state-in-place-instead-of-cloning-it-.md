---
title: "H202: matching the scan state in place instead of cloning it per byte cut code-sloc CPU 7.2%"
softschema:
  contract: fdu.performance:Experiment/v1
  schema: experiment.schema.yaml
  envelope: experiment
  status: enforced
experiment:
  id: exp-232
  title: "H202: matching the scan state in place instead of cloning it per byte cut code-sloc CPU 7.2%"
  date: "2026-12-02"
  hypotheses:
    - H202
  subject:
    tree_label: cargo-registry-src-clone
    tree_root_id: e408010eca2b22de8d0fc5a7bd2590b44d2b82c8f63e1c1674013d6b43bf9dcf
    tree_engine_digest: 933e05a6c58a54358f0fa3772a0124f0889a4d552478b898b7d04cdb98bb05f1
    tree_provenance: "An APFS clone (cp -cR) of this host's cargo registry source, ~/.cargo/registry/src, taken 2026-12-01 so no build changes it mid-run: 16,921 files, 10,383 of them Rust, 577 Python, 107 C, 15 shell, no Lean. No recipe reproduces its exact crate set."
    tree_reconstructible: false
    tree_entries: 20138
    tree_directories: 3217
    tree_files: 16921
    tree_symlinks: 0
    tree_apparent_bytes: 299651881
    tree_allocated_bytes: 345395200
    tree_max_depth: 10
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
    trials: 16
    warmups: 3
    interleaved: true
    control: "2547851d probe (const LEAN split, State::clone out of line)"
    candidate: "a36ccf9a probe (match *state)"
    control_binary:
      name: control
      sha256: d941e43ec85fbb51d7a0c14046a59238ffbeed374851ab83e1e7e3a48e81806d
      size_bytes: 3942912
      args: []
    candidate_binary:
      name: candidate
      sha256: 1fd397af00f804ee99b04de9b95318e578f194b08f037d539641161e03c288a2
      size_bytes: 3926400
      args: []
    toolchain: rustc 1.100.0 (0ef1bc386 2026-11-09)
    build_profile: release
    campaign_stage: exploratory
    confidence_interval: paired-bootstrap-median-95-v1
    stopping_rule: fixed-N-no-optional-stopping-v1
    run_artifact: docs/project/experiments/evidence/exp-232/run.json.gz
  results:
    - job: code-sloc
      start_state: cold
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 2460968437.5
          candidate_median: 2248064479.0
          control_p95_over_median: 1.433
          candidate_p95_over_median: 1.311
          change_pct: -11.086
          ci95_low_pct: -24.327
          ci95_high_pct: 1.905
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 16
        component_ns:
          control_median: 2264242041.5
          candidate_median: 2062492395.5
          control_p95_over_median: 1.478
          candidate_p95_over_median: 1.36
          change_pct: -10.945
          ci95_low_pct: -26.179
          ci95_high_pct: -0.346
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 16
        cpu_ns:
          control_median: 5240067500.0
          candidate_median: 4889763000.0
          control_p95_over_median: 1.019
          candidate_p95_over_median: 1.049
          change_pct: -7.177
          ci95_low_pct: -8.023
          ci95_high_pct: -5.263
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 16
        user_cpu_ns:
          control_median: 3840027500.0
          candidate_median: 3452946500.0
          control_p95_over_median: 1.014
          candidate_p95_over_median: 1.018
          change_pct: -9.965
          ci95_low_pct: -10.445
          ci95_high_pct: -9.085
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 16
        system_cpu_ns:
          control_median: 1395544500.0
          candidate_median: 1371240000.0
          control_p95_over_median: 1.097
          candidate_p95_over_median: 1.203
          change_pct: 0.456
          ci95_low_pct: -2.03
          ci95_high_pct: 5.257
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 16
        peak_rss_bytes:
          control_median: 31866880.0
          candidate_median: 31866880.0
          control_p95_over_median: 1.027
          candidate_p95_over_median: 1.024
          change_pct: -1.762
          ci95_low_pct: -2.02
          ci95_high_pct: 0.359
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 16
      qualification:
        campaign_stage: exploratory
        classification: inconclusive
        confirmable: false
        major_fault_delta_limit: 0.0
        noninferiority_margin_pct: 3.0
        reasons:
          - voluntary_context_switches is missing a paired percent interval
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
          involuntary_context_switches: within-limit
          major_faults: inconclusive
          minor_faults: within-limit
          peak_rss_bytes: within-limit
          system_cpu_ns: within-limit
          voluntary_context_switches: inconclusive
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
    primary_job: code-sloc
    primary_metric: cpu_ns
    change_pct: -7.177
    reason: "code-sloc cpu -7.18% [-8.02%, -5.26%], user -9.96% [-10.45%, -9.09%], past the -2% to -5% predicted; the out-of-line State::clone was 4.75% of samples in H201's profiling pass, and a36ccf9a's profiling build has no such symbol"
    commit: a36ccf9a
    kept: candidate
---
## What was predicted

H202 was registered in `5559d0ac` before any timed sample of its candidate.
H201’s profiling pass (exp-231) found `State::clone` out of line in `2547851d`: 4.75% of
the code count’s samples, a call per byte.
The piece scan matched `state.clone()` at every byte.
In the base’s single instance the derived clone is inlined.
With two instances (`scan_piece::<false>` and `scan_piece::<true>`) the compiler keeps
it out of line, and neither the base’s nor #239’s head’s profile has the symbol.
The candidate matches the place instead (`match *state`, `a36ccf9a`). That copies the
`Copy` fields the arms bind and clones nothing.
The two variants that own a buffer are handled before the match or never reach it.
Predicted −2% to −5% CPU on `code-sloc`.

## What was measured

Host, lock, subject, and primary metric as exp-230. The load average was 23.9 when the
cell started and 69.8 when it ended.
The probe at `2547851d` (`d941e43ec85f`) against the probe at `a36ccf9a`
(`1fd397af00f8`), both release builds from `git archive` exports.
16 interleaved pairs after 3 warmups.

| Metric | Control median | Candidate median | Paired change | 95% interval |
| --- | ---: | ---: | ---: | ---: |
| CPU total | 5,240.1 ms | 4,889.8 ms | −7.18% | [−8.02%, −5.26%] |
| User CPU | 3,840.0 ms | 3,452.9 ms | −9.96% | [−10.45%, −9.09%] |
| System CPU | 1,395.5 ms | 1,371.2 ms | +0.46% | [−2.03%, +5.26%] |
| Wall | 2,461.0 ms | 2,248.1 ms | −11.09% | [−24.33%, +1.91%] |

The profiling build of `a36ccf9a` has no `State::clone` symbol; `2547851d`’s has one.
A profile of `a36ccf9a` was attempted and not taken: under a load average of 55 its 40
repeats outlived the profiler’s 60-second wait.

The evidence directory holds the profiling pass’s three profiles: the base, #239’s head,
and `2547851d`. Each was taken with `sample` for 10 seconds on the profiling build,
`code-sloc` on the same subject, with counters on and the oracle off.

## Decision

Accepted: CPU −7.18%, past the −2% to −5% predicted, with the interval wholly below
zero. The whole of the saving is user time, where the scan runs.
It is larger than the clone’s 4.75% share of samples.
A self-time profile charges the call’s cost in the caller, such as registers saved
around it and the clone’s drop at the end of each arm, to the scan, not to the clone;
that is the likely remainder, and it was not measured separately.
H201’s gate is rerun with this commit as exp-233.
