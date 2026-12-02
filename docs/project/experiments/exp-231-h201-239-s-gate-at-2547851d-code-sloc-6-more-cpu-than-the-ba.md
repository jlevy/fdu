---
title: "H201: #239's gate at 2547851d, code-sloc 6% more CPU than the base, a per-byte State::clone the split left out of line"
softschema:
  contract: fdu.performance:Experiment/v1
  schema: experiment.schema.yaml
  envelope: experiment
  status: enforced
experiment:
  id: exp-231
  title: "H201: #239's gate at 2547851d, code-sloc 6% more CPU than the base, a per-byte State::clone the split left out of line"
  date: "2026-12-02"
  hypotheses:
    - H201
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
    control: "6f90fac0 probe (#239's base)"
    candidate: "2547851d probe (const LEAN split, with review A's Lean fixes)"
    control_binary:
      name: control
      sha256: 286afc5425704cdea4db2eb43f98eae33a54973d4d68f6bd0602aa28caf1e6ad
      size_bytes: 3926384
      args: []
    candidate_binary:
      name: candidate
      sha256: d941e43ec85fbb51d7a0c14046a59238ffbeed374851ab83e1e7e3a48e81806d
      size_bytes: 3942912
      args: []
    toolchain: rustc 1.100.0 (0ef1bc386 2026-11-09)
    build_profile: release
    campaign_stage: exploratory
    confidence_interval: paired-bootstrap-median-95-v1
    stopping_rule: fixed-N-no-optional-stopping-v1
    run_artifact: docs/project/experiments/evidence/exp-231/run.json.gz
  results:
    - job: code-sloc
      start_state: cold
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 1572273250.0
          candidate_median: 1495510729.0
          control_p95_over_median: 1.433
          candidate_p95_over_median: 1.715
          change_pct: -0.817
          ci95_low_pct: -10.211
          ci95_high_pct: 19.149
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 16
        component_ns:
          control_median: 1431513187.5
          candidate_median: 1351876187.5
          control_p95_over_median: 1.411
          candidate_p95_over_median: 1.775
          change_pct: -1.226
          ci95_low_pct: -11.135
          ci95_high_pct: 20.377
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 16
        cpu_ns:
          control_median: 5154362500.0
          candidate_median: 5447575000.0
          control_p95_over_median: 1.057
          candidate_p95_over_median: 1.067
          change_pct: 5.966
          ci95_low_pct: 4.517
          ci95_high_pct: 6.98
          significant: false
          passes_acceptance: false
          ci_excludes_zero: true
          direction: regressed
          noninferiority: inferior
          pairs: 16
        user_cpu_ns:
          control_median: 3581818000.0
          candidate_median: 3850298000.0
          control_p95_over_median: 1.01
          candidate_p95_over_median: 1.009
          change_pct: 7.58
          ci95_low_pct: 6.671
          ci95_high_pct: 8.374
          significant: false
          passes_acceptance: false
          ci_excludes_zero: true
          direction: regressed
          noninferiority: inferior
          pairs: 16
        system_cpu_ns:
          control_median: 1585647000.0
          candidate_median: 1612311500.0
          control_p95_over_median: 1.184
          candidate_p95_over_median: 1.232
          change_pct: 3.096
          ci95_low_pct: -4.777
          ci95_high_pct: 5.818
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 16
        peak_rss_bytes:
          control_median: 31670272.0
          candidate_median: 31793152.0
          control_p95_over_median: 1.011
          candidate_p95_over_median: 1.02
          change_pct: 0.802
          ci95_low_pct: 0.052
          ci95_high_pct: 1.847
          significant: false
          passes_acceptance: false
          ci_excludes_zero: true
          direction: regressed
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
    - job: content-basic
      start_state: cold
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 2303188562.0
          candidate_median: 2345698791.5
          control_p95_over_median: 1.367
          candidate_p95_over_median: 1.288
          change_pct: 5.403
          ci95_low_pct: -16.641
          ci95_high_pct: 19.522
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 16
        component_ns:
          control_median: 2070577666.5
          candidate_median: 1988774875.0
          control_p95_over_median: 1.398
          candidate_p95_over_median: 1.363
          change_pct: 3.799
          ci95_low_pct: -21.306
          ci95_high_pct: 19.377
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 16
        cpu_ns:
          control_median: 2617794000.0
          candidate_median: 2616935000.0
          control_p95_over_median: 1.027
          candidate_p95_over_median: 1.089
          change_pct: -1.359
          ci95_low_pct: -4.463
          ci95_high_pct: 2.391
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 16
        user_cpu_ns:
          control_median: 1210231000.0
          candidate_median: 1205093500.0
          control_p95_over_median: 1.022
          candidate_p95_over_median: 1.017
          change_pct: -0.647
          ci95_low_pct: -1.525
          ci95_high_pct: 0.424
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 16
        system_cpu_ns:
          control_median: 1397683500.0
          candidate_median: 1397895500.0
          control_p95_over_median: 1.057
          candidate_p95_over_median: 1.178
          change_pct: -2.539
          ci95_low_pct: -7.7
          ci95_high_pct: 5.212
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 16
        peak_rss_bytes:
          control_median: 31195136.0
          candidate_median: 31285248.0
          control_p95_over_median: 1.015
          candidate_p95_over_median: 1.016
          change_pct: 0.027
          ci95_low_pct: -0.602
          ci95_high_pct: 1.681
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
          voluntary_context_switches: within-limit
        policy_stable: null
        policy_rule: null
    - job: default-tree
      start_state: warm
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 109569791.5
          candidate_median: 110373958.5
          control_p95_over_median: 1.239
          candidate_p95_over_median: 1.069
          change_pct: -1.637
          ci95_low_pct: -12.057
          ci95_high_pct: 4.452
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 16
        component_ns:
          control_median: 104623041.5
          candidate_median: 103989208.5
          control_p95_over_median: 1.183
          candidate_p95_over_median: 1.084
          change_pct: -0.329
          ci95_low_pct: -10.252
          ci95_high_pct: 4.354
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 16
        cpu_ns:
          control_median: 408890000.0
          candidate_median: 421907000.0
          control_p95_over_median: 1.213
          candidate_p95_over_median: 1.202
          change_pct: -0.155
          ci95_low_pct: -5.206
          ci95_high_pct: 14.714
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 16
        user_cpu_ns:
          control_median: 25805000.0
          candidate_median: 25059000.0
          control_p95_over_median: 1.039
          candidate_p95_over_median: 1.062
          change_pct: -2.645
          ci95_low_pct: -4.583
          ci95_high_pct: 1.5
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 16
        system_cpu_ns:
          control_median: 382707500.0
          candidate_median: 396148000.0
          control_p95_over_median: 1.227
          candidate_p95_over_median: 1.216
          change_pct: 0.128
          ci95_low_pct: -5.609
          ci95_high_pct: 15.997
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 16
        peak_rss_bytes:
          control_median: 7741440.0
          candidate_median: 7733248.0
          control_p95_over_median: 1.029
          candidate_p95_over_median: 1.042
          change_pct: 0.313
          ci95_low_pct: -2.296
          ci95_high_pct: 1.961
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
    - job: text-prose
      start_state: cold
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 3065581208.5
          candidate_median: 2553714500.0
          control_p95_over_median: 1.098
          candidate_p95_over_median: 1.17
          change_pct: -7.816
          ci95_low_pct: -22.549
          ci95_high_pct: -1.024
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 16
        component_ns:
          control_median: 2634210625.0
          candidate_median: 2308520812.5
          control_p95_over_median: 1.175
          candidate_p95_over_median: 1.169
          change_pct: -8.474
          ci95_low_pct: -22.545
          ci95_high_pct: 2.006
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 16
        cpu_ns:
          control_median: 2677986000.0
          candidate_median: 2740311000.0
          control_p95_over_median: 1.053
          candidate_p95_over_median: 1.047
          change_pct: 2.578
          ci95_low_pct: 0.685
          ci95_high_pct: 3.094
          significant: false
          passes_acceptance: false
          ci_excludes_zero: true
          direction: regressed
          noninferiority: inconclusive
          pairs: 16
        user_cpu_ns:
          control_median: 1369065500.0
          candidate_median: 1386318000.0
          control_p95_over_median: 1.027
          candidate_p95_over_median: 1.027
          change_pct: 1.266
          ci95_low_pct: 0.786
          ci95_high_pct: 1.967
          significant: false
          passes_acceptance: false
          ci_excludes_zero: true
          direction: regressed
          noninferiority: noninferior
          pairs: 16
        system_cpu_ns:
          control_median: 1295832000.0
          candidate_median: 1359931000.0
          control_p95_over_median: 1.114
          candidate_p95_over_median: 1.091
          change_pct: 3.014
          ci95_low_pct: -0.087
          ci95_high_pct: 5.217
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 16
        peak_rss_bytes:
          control_median: 33456128.0
          candidate_median: 34021376.0
          control_p95_over_median: 1.032
          candidate_p95_over_median: 1.016
          change_pct: 1.085
          ci95_low_pct: 0.147
          ci95_high_pct: 2.878
          significant: false
          passes_acceptance: false
          ci_excludes_zero: true
          direction: regressed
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
    decision: superseded
    primary_job: code-sloc
    primary_metric: cpu_ns
    change_pct: 5.966
    reason: "not a speed decision: #239's gate; code-sloc cpu +5.97% [+4.52%, +6.98%], inferior at +3%; content-basic -1.36% [-4.46%, +2.39%], non-inferior; default-tree -0.15% [-5.21%, +14.71%] and text-prose +2.58% [+0.69%, +3.09%], inconclusive; the profiling pass found State::clone out of line at 4.75% of samples, fixed as H202 and the gate rerun as exp-233"
    commit: 2547851d
    kept: neither
---
## What was predicted

H201 was registered in `b2367bfb` before any timed sample.
It is [#239](https://github.com/jlevy/fdu/pull/239)’s gate against its base `6f90fac0`
by the maintainer’s bar of 2026-12-01: code analysis may cost more only when it runs,
and Lean’s rules cost non-Lean files nothing.
With the counter off, the layer’s only change on the path is three more file-type rules
(`.lean` and the Lake outputs).
Predicted non-inferior at +3% on CPU and wall for `default-tree` (no analysis),
`content-basic` (lines), and `text-prose` (words), and on CPU for `code-sloc`, whose
non-Lean instance was meant to be the base’s loop.
An inconclusive interval is rerun; an inferior one gets one profiling pass.

## What was measured

Host, lock, subject, and primary metric as exp-230; the load average was 67.0 when the
cell started and 26.8 when it ended.
The probe at `6f90fac0` (`286afc542570`) against the probe at `2547851d`
(`d941e43ec85f`), 16 interleaved pairs after 3 warmups in each job.

| Job | CPU, paired change [95%] | User CPU | Wall |
| --- | --- | --- | --- |
| `default-tree` | −0.15% [−5.21%, +14.71%] | −2.65% [−4.58%, +1.50%] | −1.64% [−12.06%, +4.45%] |
| `content-basic` | −1.36% [−4.46%, +2.39%] | −0.65% [−1.52%, +0.42%] | +5.40% [−16.64%, +19.52%] |
| `text-prose` | +2.58% [+0.69%, +3.09%] | +1.27% [+0.79%, +1.97%] | −7.82% [−22.55%, −1.02%] |
| `code-sloc` | +5.97% [+4.52%, +6.98%] | +7.58% [+6.67%, +8.37%] | −0.82% [−10.21%, +19.15%] |

`content-basic` is non-inferior on CPU. `default-tree` and `text-prose` are inconclusive
at +3% on CPU: the first is a wide interval around no change, and the second’s upper
bound reaches +3.09%. Wall time on this host decides nothing.
`code-sloc` is inferior: 6% more CPU than the base, all of it user time, on a tree with
no Lean.

**The profiling pass.** This run’s inferior result did not trigger it: the pass came
first. This run started at 00:52:28Z on 2026-12-02, after the fix the pass led to
(`a36ccf9a`, 00:51:40Z) and after H202’s registration (`5559d0ac`, 00:52:00Z), so its
result confirms what the profile had found.
The last timed result before the fix was exp-230 (00:45:17Z to 00:48:10Z), which found
half of H200’s predicted saving.
No earlier timed attempt at this gate is among the committed artifacts, and none was
found on the host. (Corrected, review B3 on
[#239](https://github.com/jlevy/fdu/pull/239): this section first read as the pass the
registered rule gives an inferior result.)
`sample` ran for 10 seconds on the profiling build of each arm, `code-sloc` on the same
subject, with counters on:

| Symbol (share of samples) | Base `6f90fac0` | #239’s head `d08f3713` | `2547851d` |
| --- | ---: | ---: | ---: |
| `CodeAccumulator::scan`, the piece scan inlined | 20.97% | 25.17% | 19.59% |
| `State::clone` | — | — | 4.75% |
| `CodeAccumulator::push` | 4.15% | 4.90% | 4.39% |
| `heredoc_open` | 2.35% | 2.21% | 2.11% |
| `rust_raw_open` | inlined | 1.51% | out of line, under the top 40 |

The non-Lean instance is the base’s loop at the source level, but not in the binary.
The scan matches `state.clone()` at every byte.
In the base’s single instance the derived clone is inlined into the loop; with two
instances the compiler keeps `State::clone` out of line, so every byte of every non-Lean
file pays a call. That is general counter cost created by the split, not Lean work, and
it is registered and fixed as H202.

## Decision

Superseded. The candidate measured here does not ship: H202 removes the per-byte clone
(`a36ccf9a`), and H201’s gate is rerun with that commit as exp-233.
