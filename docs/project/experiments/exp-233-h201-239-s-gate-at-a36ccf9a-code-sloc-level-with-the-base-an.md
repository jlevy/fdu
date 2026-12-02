---
title: "H201: #239's gate at a36ccf9a, code-sloc level with the base and code-off timing inconclusive"
softschema:
  contract: fdu.performance:Experiment/v1
  schema: experiment.schema.yaml
  envelope: experiment
  status: enforced
experiment:
  id: exp-233
  title: "H201: #239's gate at a36ccf9a, code-sloc level with the base and code-off timing inconclusive"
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
    candidate: "a36ccf9a probe (#239 with review A1)"
    control_binary:
      name: control
      sha256: 286afc5425704cdea4db2eb43f98eae33a54973d4d68f6bd0602aa28caf1e6ad
      size_bytes: 3926384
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
    run_artifact: docs/project/experiments/evidence/exp-233/run.json.gz
  results:
    - job: code-sloc
      start_state: cold
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 1354235812.5
          candidate_median: 1287260646.0
          control_p95_over_median: 2.122
          candidate_p95_over_median: 1.447
          change_pct: -13.684
          ci95_low_pct: -33.237
          ci95_high_pct: 16.539
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 16
        component_ns:
          control_median: 1230206541.5
          candidate_median: 1160841312.5
          control_p95_over_median: 2.152
          candidate_p95_over_median: 1.425
          change_pct: -15.635
          ci95_low_pct: -36.669
          ci95_high_pct: 14.386
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 16
        cpu_ns:
          control_median: 5208102000.0
          candidate_median: 5139491000.0
          control_p95_over_median: 1.116
          candidate_p95_over_median: 1.126
          change_pct: 0.403
          ci95_low_pct: -2.055
          ci95_high_pct: 1.504
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 16
        user_cpu_ns:
          control_median: 3585599500.0
          candidate_median: 3470441500.0
          control_p95_over_median: 1.024
          candidate_p95_over_median: 1.01
          change_pct: -3.304
          ci95_low_pct: -4.366
          ci95_high_pct: -2.364
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 16
        system_cpu_ns:
          control_median: 1680421500.0
          candidate_median: 1688336000.0
          control_p95_over_median: 1.331
          candidate_p95_over_median: 1.383
          change_pct: 6.859
          ci95_low_pct: 0.521
          ci95_high_pct: 10.481
          significant: false
          passes_acceptance: false
          ci_excludes_zero: true
          direction: regressed
          noninferiority: inconclusive
          pairs: 16
        peak_rss_bytes:
          control_median: 31768576.0
          candidate_median: 31653888.0
          control_p95_over_median: 1.022
          candidate_p95_over_median: 1.028
          change_pct: -0.389
          ci95_low_pct: -1.718
          ci95_high_pct: 0.507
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
          control_median: 755757708.5
          candidate_median: 717127313.0
          control_p95_over_median: 1.478
          candidate_p95_over_median: 1.1
          change_pct: -3.718
          ci95_low_pct: -18.031
          ci95_high_pct: 1.001
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 16
        component_ns:
          control_median: 617242541.5
          candidate_median: 587587958.5
          control_p95_over_median: 1.563
          candidate_p95_over_median: 1.13
          change_pct: -1.26
          ci95_low_pct: -16.936
          ci95_high_pct: 2.262
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 16
        cpu_ns:
          control_median: 3451285500.0
          candidate_median: 3836417000.0
          control_p95_over_median: 1.221
          candidate_p95_over_median: 1.078
          change_pct: 6.779
          ci95_low_pct: -1.512
          ci95_high_pct: 14.528
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 16
        user_cpu_ns:
          control_median: 1192560500.0
          candidate_median: 1199975500.0
          control_p95_over_median: 1.015
          candidate_p95_over_median: 1.014
          change_pct: 0.001
          ci95_low_pct: -0.583
          ci95_high_pct: 0.299
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 16
        system_cpu_ns:
          control_median: 2261064500.0
          candidate_median: 2598545000.0
          control_p95_over_median: 1.336
          candidate_p95_over_median: 1.13
          change_pct: 10.574
          ci95_low_pct: -1.776
          ci95_high_pct: 21.41
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 16
        peak_rss_bytes:
          control_median: 31006720.0
          candidate_median: 30990336.0
          control_p95_over_median: 1.018
          candidate_p95_over_median: 1.025
          change_pct: -0.025
          ci95_low_pct: -1.891
          ci95_high_pct: 1.586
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
    - job: default-tree
      start_state: warm
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 99062667.0
          candidate_median: 97862354.0
          control_p95_over_median: 1.161
          candidate_p95_over_median: 1.179
          change_pct: 0.465
          ci95_low_pct: -3.351
          ci95_high_pct: 5.509
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 16
        component_ns:
          control_median: 92661250.0
          candidate_median: 91241166.5
          control_p95_over_median: 1.077
          candidate_p95_over_median: 1.206
          change_pct: 1.223
          ci95_low_pct: -4.043
          ci95_high_pct: 5.219
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 16
        cpu_ns:
          control_median: 418342000.0
          candidate_median: 435096500.0
          control_p95_over_median: 1.153
          candidate_p95_over_median: 1.167
          change_pct: -1.456
          ci95_low_pct: -14.848
          ci95_high_pct: 7.865
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 16
        user_cpu_ns:
          control_median: 26207000.0
          candidate_median: 26393000.0
          control_p95_over_median: 1.069
          candidate_p95_over_median: 1.056
          change_pct: 0.435
          ci95_low_pct: -2.844
          ci95_high_pct: 4.844
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 16
        system_cpu_ns:
          control_median: 392757000.0
          candidate_median: 408548000.0
          control_p95_over_median: 1.156
          candidate_p95_over_median: 1.174
          change_pct: -1.844
          ci95_low_pct: -15.092
          ci95_high_pct: 8.485
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 16
        peak_rss_bytes:
          control_median: 7725056.0
          candidate_median: 7749632.0
          control_p95_over_median: 1.035
          candidate_p95_over_median: 1.015
          change_pct: -0.953
          ci95_low_pct: -2.049
          ci95_high_pct: 1.042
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
    - job: text-prose
      start_state: cold
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 1196908999.5
          candidate_median: 1245278083.0
          control_p95_over_median: 1.485
          candidate_p95_over_median: 1.541
          change_pct: 9.657
          ci95_low_pct: -4.892
          ci95_high_pct: 24.011
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 16
        component_ns:
          control_median: 1037396895.5
          candidate_median: 1016766187.5
          control_p95_over_median: 1.514
          candidate_p95_over_median: 1.639
          change_pct: 9.878
          ci95_low_pct: -7.975
          ci95_high_pct: 26.472
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 16
        cpu_ns:
          control_median: 2885148000.0
          candidate_median: 2932933000.0
          control_p95_over_median: 1.231
          candidate_p95_over_median: 1.122
          change_pct: 1.315
          ci95_low_pct: -2.449
          ci95_high_pct: 1.764
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 16
        user_cpu_ns:
          control_median: 1363308000.0
          candidate_median: 1376290000.0
          control_p95_over_median: 1.019
          candidate_p95_over_median: 1.026
          change_pct: 0.571
          ci95_low_pct: -0.387
          ci95_high_pct: 2.699
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: noninferior
          pairs: 16
        system_cpu_ns:
          control_median: 1514134500.0
          candidate_median: 1537944000.0
          control_p95_over_median: 1.477
          candidate_p95_over_median: 1.239
          change_pct: -0.124
          ci95_low_pct: -4.141
          ci95_high_pct: 3.298
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 16
        peak_rss_bytes:
          control_median: 33783808.0
          candidate_median: 33824768.0
          control_p95_over_median: 1.037
          candidate_p95_over_median: 1.022
          change_pct: 0.267
          ci95_low_pct: -1.162
          ci95_high_pct: 1.882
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
  reference_tools: []
  complexity:
    lines_changed: 0
    new_dependencies: []
    new_unsafe_blocks: 0
    new_failure_modes: []
    notes: ""
  verdict:
    decision: rejected
    primary_job: code-sloc
    primary_metric: cpu_ns
    change_pct: 0.403
    reason: "not a speed decision: #239's gate rerun on the shipped commit; code-sloc cpu +0.40% [-2.06%, +1.50%], non-inferior at +3%, user -3.30% [-4.37%, -2.36%]; text-prose cpu +1.31% [-2.45%, +1.76%], non-inferior, but wall +9.66% [-4.89%, +24.01%] inconclusive; content-basic user +0.00% [-0.58%, +0.30%] and wall non-inferior, but cpu +6.78% [-1.51%, +14.53%] inconclusive on system time; default-tree cpu -1.46% [-14.85%, +7.87%], user +0.43% [-2.84%, +4.84%], and wall +0.47% [-3.35%, +5.51%], inconclusive; with code analysis off the head executes the base's instructions (review B on #239), and the rerun of the three code-off jobs on cpu and wall is open as fdu-h6c4"
    commit: a36ccf9a
    kept: candidate
---
## What was predicted

H201, as registered in `b2367bfb` (see exp-231), rerun as H202’s registration in
`5559d0ac` required: the gate is the shipped commit’s, and exp-231 measured `2547851d`,
which H202 superseded.
The prediction was non-inferior at +3% on CPU and wall for `default-tree` (no analysis),
`content-basic` (lines), and `text-prose` (words), and on CPU for `code-sloc`.

## What was measured

Host, lock, subject, and primary metric as exp-230. The load average was 20.0 when the
cell started and 40.6 when it ended.
The probe at `6f90fac0` (`286afc542570`) against the probe at `a36ccf9a`
(`1fd397af00f8`), 16 interleaved pairs after 3 warmups in each job.
The tree was verified unchanged across the run.

| Job | CPU, paired change [95%] | User CPU | System CPU | Wall |
| --- | --- | --- | --- | --- |
| `default-tree` | −1.46% [−14.85%, +7.87%] | +0.43% [−2.84%, +4.84%] | −1.84% [−15.09%, +8.48%] | +0.47% [−3.35%, +5.51%] |
| `content-basic` | +6.78% [−1.51%, +14.53%] | +0.00% [−0.58%, +0.30%] | +10.57% [−1.78%, +21.41%] | −3.72% [−18.03%, +1.00%] |
| `text-prose` | +1.31% [−2.45%, +1.76%] | +0.57% [−0.39%, +2.70%] | −0.12% [−4.14%, +3.30%] | +9.66% [−4.89%, +24.01%] |
| `code-sloc` | +0.40% [−2.06%, +1.50%] | −3.30% [−4.37%, −2.36%] | +6.86% [+0.52%, +10.48%] | −13.68% [−33.24%, +16.54%] |

- **Code counted (`code-sloc`):** non-inferior on CPU at +3%, and user time, where the
  counter runs, is 3.3% *below* the base’s. With the clone gone, the non-Lean scan is
  cheaper than the base’s, which cloned per byte too, inlined.
- **Words (`text-prose`):** non-inferior on CPU and on user CPU. exp-231’s +1.27%
  user-CPU shift on this job does not reproduce.
  Wall, which H201 registered too, is inconclusive: +9.66% [−4.89%, +24.01%].
- **Lines (`content-basic`):** user CPU +0.00% [−0.58%, +0.30%], non-inferior.
  Total CPU is inconclusive because system time spread by ±10% across pairs; the same
  job’s system time moved −2.54% in exp-231 with the same code on the path.
- **No analysis (`default-tree`):** every interval is centered near zero but too wide to
  call at +3%: user CPU’s upper bound is +4.84%, and wall’s is +5.51%.

System time is the kernel’s file reads and directory walk, identical work in both arms,
and it moved by up to ±10% between pairs with the load between 20 and 41.

## Decision

Not a speed decision: the layer ships regardless.
On the maintainer’s bar, Lean costs non-Lean files nothing: `code-sloc` CPU +0.40%
[−2.06%, +1.50%], user −3.30%. With code analysis off, this run’s timing does not settle
the bar. By H201’s registered rule, non-inferior at +3% on CPU and wall:

- `content-basic` is non-inferior on wall and user CPU, and inconclusive on total CPU.
- `text-prose` is non-inferior on CPU, and inconclusive on wall.
- `default-tree` is inconclusive on CPU, user CPU, and wall.

**Corrected** (review B1 on [#239](https://github.com/jlevy/fdu/pull/239)): this section
said code analysis off costs nothing measurable in user CPU, all centered at zero, but
`default-tree`’s user CPU, +0.43% [−2.84%, +4.84%], is inconclusive, and the wall cells
were left out. What answers the bar with code analysis off is not this timing: the head
executes the same instructions as the base.
In the code, the counter, and every Lean site with it, is reachable only when code is
analyzed. Review B’s callgrind counts on Linux x86-64 agree: lines at one worker, base
17,289,878,440 and head 17,290,529,094 (+0.004%); no analysis, head 117.85 M, between
the base’s two runs, 117.38 M and 118.13 M. CPU time on that host was +1.8% to +2.4% for
lines in three cells and +1.2% and +3.7% for no analysis in two, with those identical
instructions: code placement, not work.
The rerun of the three code-off jobs on CPU and wall, with an instruction-count arm, is
open as `fdu-h6c4`.
