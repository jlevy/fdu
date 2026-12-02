---
title: "H200: Lean's lexer sites compiled out of the other languages' scan cut code-sloc CPU 3.5% on a tree with no Lean"
softschema:
  contract: fdu.performance:Experiment/v1
  schema: experiment.schema.yaml
  envelope: experiment
  status: enforced
experiment:
  id: exp-230
  title: "H200: Lean's lexer sites compiled out of the other languages' scan cut code-sloc CPU 3.5% on a tree with no Lean"
  date: "2026-12-02"
  hypotheses:
    - H200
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
    control: "d08f3713 probe (#239's head)"
    candidate: "2547851d probe (const LEAN split, with review A's Lean fixes)"
    control_binary:
      name: control
      sha256: 886ebbf74b84d60126fb16f605fa26881b00af3320b81aca44b1fed0649c2d8a
      size_bytes: 3926400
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
    run_artifact: docs/project/experiments/evidence/exp-230/run.json.gz
  results:
    - job: code-sloc
      start_state: cold
      invalid_samples: 0
      metrics:
        wall_ns:
          control_median: 2162401521.0
          candidate_median: 2334843000.0
          control_p95_over_median: 1.516
          candidate_p95_over_median: 1.309
          change_pct: 3.647
          ci95_low_pct: -10.275
          ci95_high_pct: 22.403
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 16
        component_ns:
          control_median: 2015627666.5
          candidate_median: 2156780583.5
          control_p95_over_median: 1.559
          candidate_p95_over_median: 1.343
          change_pct: 2.631
          ci95_low_pct: -10.951
          ci95_high_pct: 24.744
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 16
        cpu_ns:
          control_median: 5465980000.0
          candidate_median: 5277490000.0
          control_p95_over_median: 1.037
          candidate_p95_over_median: 1.061
          change_pct: -3.539
          ci95_low_pct: -5.567
          ci95_high_pct: -2.133
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 16
        user_cpu_ns:
          control_median: 4011588500.0
          candidate_median: 3833011500.0
          control_p95_over_median: 1.012
          candidate_p95_over_median: 1.017
          change_pct: -4.212
          ci95_low_pct: -4.923
          ci95_high_pct: -3.926
          significant: true
          passes_acceptance: true
          ci_excludes_zero: true
          direction: improved
          noninferiority: superior
          pairs: 16
        system_cpu_ns:
          control_median: 1434689500.0
          candidate_median: 1415637000.0
          control_p95_over_median: 1.196
          candidate_p95_over_median: 1.284
          change_pct: -2.336
          ci95_low_pct: -7.78
          ci95_high_pct: 4.141
          significant: false
          passes_acceptance: false
          ci_excludes_zero: false
          direction: unclear
          noninferiority: inconclusive
          pairs: 16
        peak_rss_bytes:
          control_median: 31866880.0
          candidate_median: 32030720.0
          control_p95_over_median: 1.03
          candidate_p95_over_median: 1.014
          change_pct: 0.663
          ci95_low_pct: -2.944
          ci95_high_pct: 2.495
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
    change_pct: -3.539
    reason: "code-sloc cpu -3.54% [-5.57%, -2.13%], user -4.21% [-4.92%, -3.93%], on a shared host (load 30 to 87), half the -7% to -10% predicted; the split left State::clone out of line, which H202 removes"
    commit: 2547851d
    kept: candidate
---
## What was predicted

H200 was registered in `b2367bfb` before any timed sample.
Review A1 on [#239](https://github.com/jlevy/fdu/pull/239) found the Lean counter’s
identifier flag maintained for every language: recomputed at every code byte, cleared at
every whitespace byte and quote, with a `Language::Lean` test on every byte in normal
state. It measured the command line’s code count at +10.4% [+9.0%, +12.0%] CPU over the
base at one worker. The candidate monomorphizes the piece scan on `const LEAN: bool`
(`da7644c9`), so every Lean site, and every read and write of the flag, is compiled out
of the other languages’ instance.
Predicted −7% to −10% CPU on `code-sloc`, the review’s regression diluted by the
metadata scan.

## What was measured

**Host.** This Apple M1 Pro (8 performance and 2 efficiency cores), macOS, shared with
other agents’ builds and tests: the load average was 29.8 when the cell started and 87.0
when it ended.
Every timed command on the host takes one lock, so no two timings overlap,
but the host was never quiet.
That is why the primary metric is the process’s own CPU, declared in the registration.

**Subject.** `cargo-registry-src-clone`, an APFS clone of this host’s cargo registry
source taken so no build changes it mid-run: 16,921 files in 20,138 entries, 10,383 of
them Rust, 577 Python, 107 C sources and headers, 15 shell scripts, and no Lean.
Every file `code-sloc` counts is non-Lean, which is what H200 is about.

**Arms.** The probe at #239’s head `d08f3713` (`886ebbf74b84`) against the probe at
`2547851d` (`d941e43ec85f`): the restructure, with review A’s Lean-only fixes on top.
Both built with the release profile from `git archive` exports, never from a working
tree. 16 interleaved pairs after 3 warmups.

| Metric | Control median | Candidate median | Paired change | 95% interval |
| --- | ---: | ---: | ---: | ---: |
| CPU total | 5,466.0 ms | 5,277.5 ms | −3.54% | [−5.57%, −2.13%] |
| User CPU | 4,011.6 ms | 3,833.0 ms | −4.21% | [−4.92%, −3.93%] |
| System CPU | 1,434.7 ms | 1,415.6 ms | −2.34% | [−7.78%, +4.14%] |
| Wall | 2,162.4 ms | 2,334.8 ms | +3.65% | [−10.28%, +22.40%] |

Wall time on this host says nothing either way; user CPU, where the counter runs, moved
by −4.2% with a tight interval.

## Decision

Accepted on the registered primary metric: CPU −3.54%, at least 3% faster with the 95%
interval wholly below zero.
The effect is half the predicted −7% to −10%. The profiling pass of H201 shows why: the
split left the derived `State::clone` out of line, a call per byte (H202), which gave
back part of the gain.
The restructure ships, with H202’s fix on top.
