---
title: macOS empty token sink comparison invalidated by reference fingerprint drift
softschema:
  contract: fdu.performance:Experiment/v1
  schema: experiment.schema.yaml
  envelope: experiment
  status: enforced
experiment:
  id: exp-234
  title: macOS empty token sink comparison invalidated by reference fingerprint drift
  date: "2026-12-04"
  hypotheses: []
  subject:
    tree_label: fdu-6973c3e4
    tree_root_id: 1cea5d343bff3a00c37db3c78dc0851715c8fe05f2388ea1820acbfd12d1ffee
    tree_engine_digest: c832fc0915c9d573a17a15461b0d2c09c246481ac1919c60c38d90acda364f1f
    tree_provenance: "Git archive from jlevy/fdu commit 6973c3e4c8545b05bee536f44f5ba91fd32bd595, extracted to a dedicated reference directory. An independent byte comparison verified all 1,307 file payloads and paths."
    tree_reconstructible: true
    tree_entries: 1533
    tree_directories: 226
    tree_files: 1307
    tree_symlinks: 0
    tree_apparent_bytes: 42944094
    tree_allocated_bytes: 45830144
    tree_max_depth: 8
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
    trials: 20
    warmups: 3
    interleaved: true
    control: "6973c3e4 exact parent, release probe SHA-256 27b8d9bbe0f1463d2414a03797725b5f22d9896ea35c02ec366c913d439f9221"
    candidate: "6de5a87e isolated empty token sink, release probe SHA-256 a773297352de9d465affe62140c3a4f3edc4b25d26a62b33fc54e060ed25d789"
    control_binary:
      name: control
      sha256: 27b8d9bbe0f1463d2414a03797725b5f22d9896ea35c02ec366c913d439f9221
      size_bytes: 4075168
      args: []
    candidate_binary:
      name: candidate
      sha256: a773297352de9d465affe62140c3a4f3edc4b25d26a62b33fc54e060ed25d789
      size_bytes: 4075168
      args: []
    toolchain: rustc 1.100.0 (0ef1bc386 2026-11-09)
    build_profile: release
    campaign_stage: held-out
    confidence_interval: paired-bootstrap-median-95-v1
    stopping_rule: fixed-N-no-optional-stopping-v1
    run_artifact: docs/project/experiments/evidence/exp-234/run.json.gz
  results:
    - job: all-units-cache-hit
      start_state: warm
      invalid_samples: 40
      metrics: {}
      qualification:
        campaign_stage: held-out
        classification: inconclusive
        confirmable: false
        reasons:
          - missing wall_ns evidence
        policy_stable: null
        policy_rule: null
    - job: code-sloc
      start_state: cold
      invalid_samples: 40
      metrics: {}
      qualification:
        campaign_stage: held-out
        classification: inconclusive
        confirmable: false
        reasons:
          - missing wall_ns evidence
        policy_stable: null
        policy_rule: null
    - job: code-sloc-cache-hit
      start_state: warm
      invalid_samples: 40
      metrics: {}
      qualification:
        campaign_stage: held-out
        classification: inconclusive
        confirmable: false
        reasons:
          - missing wall_ns evidence
        policy_stable: null
        policy_rule: null
    - job: default-tree
      start_state: warm
      invalid_samples: 40
      metrics: {}
      qualification:
        campaign_stage: held-out
        classification: inconclusive
        confirmable: false
        reasons:
          - missing wall_ns evidence
        policy_stable: null
        policy_rule: null
    - job: default-tree-first
      start_state: cold
      invalid_samples: 40
      metrics: {}
      qualification:
        campaign_stage: held-out
        classification: inconclusive
        confirmable: false
        reasons:
          - missing wall_ns evidence
        policy_stable: null
        policy_rule: null
    - job: markdown-prose
      start_state: cold
      invalid_samples: 40
      metrics: {}
      qualification:
        campaign_stage: held-out
        classification: inconclusive
        confirmable: false
        reasons:
          - missing wall_ns evidence
        policy_stable: null
        policy_rule: null
    - job: text-prose
      start_state: cold
      invalid_samples: 40
      metrics: {}
      qualification:
        campaign_stage: held-out
        classification: inconclusive
        confirmable: false
        reasons:
          - missing wall_ns evidence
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
    decision: blocked
    primary_job: default-tree-first
    primary_metric: wall_ns
    change_pct: null
    reason: All 280 timed samples disagree with the registered metadata fingerprint. The source payload still matches the Git archive. Some observations also exceeded the predeclared quiet-host budget.
    commit: null
    kept: neither
---
# macOS empty token sink comparison invalidated by reference fingerprint drift

## Hypothesis

—: *state what you expected to be slow, why, and which metric would move.*

## What was tried

*The smallest change that tests the hypothesis.*

## What the numbers said

*Read the tables in the frontmatter.
Say what surprised you.*

## Verdict

**BLOCKED** — All 280 timed samples disagree with the registered metadata fingerprint.
The source payload still matches the Git archive.
Some observations also exceeded the predeclared quiet-host budget.
