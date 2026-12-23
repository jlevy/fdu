---
type: is
id: is-01maj4mhhzsvw3pcmabnee0j3h
title: "Handoff: Campaign 3 Tier 2 Linux Cloud validation & optimization loop"
kind: task
status: open
priority: 1
version: 2
spec_path: docs/project/guides/performance-tier-2-linux-handoff.md
definition:
  text: |
    # Performance Campaign 3 — Tier 2 Linux Cloud Handoff

    Turnkey runbook for executing Tier 2 of Performance Campaign 3 (`fdu-mqii`, Tier 2
    execution epic `fdu-plyw`, handoff bead `fdu-ywr9`, packaging bead `fdu-8d8o`) on a
    dedicated Linux cloud instance (`x86_64` or `arm64`, ext4/xfs/NVMe).
    Tier 1 completed Blocks 0–6 on bare-metal macOS Apple Silicon (M1 Pro, internal APFS +
    external HFS+) across formal GitHub Stack `#505` (draft PRs `#496`–`#501`, `#503`,
    `#504`; merge task `fdu-8cz0`, merge handoff `fdu-zph7`; `exp-237`–`exp-248`,
    `H203`–`H223`). Tier 2 validates those gains on quiet Linux hardware (`fdu-39qp`),
    closes the Linux floor-scoreboard (`fdu-z2h6`), peer-comparison (`fdu-pxb7`), and
    performance-index (`fdu-iwmq`) gaps, executes Linux-only optimization blocks (`H224`+:
    `fdu-tzv3`, `fdu-6kvv`, `fdu-lz25`, `fdu-78q6`, `fdu-dmcv`, `fdu-pdne`), and prepares
    quote-grade numbers for a public `README.md#speed` and
    `docs/performance-measurements.md` refresh (`fdu-qmnh`).

    Follow [the performance loop protocol](performance-loop.md) and
    [the unattended runbook](performance-loop-runbook.md) for every measurement, recording,
    and commit rule. This guide supplies the exact pins, provisioning steps, subjects,
    commands, and prioritized Linux queue so a fresh agent session can execute Tier 2 cold.

    ## 1. Tier 1 Summary & Baseline Pins

    ### Reference Commits

    | Role | Ref / PR | Commit | Notes |
    | --- | --- | --- | --- |
    | Shipped release baseline | Tag `v0.8.0` | `d580ec93c` | Exact shipped `v0.8.0` CLI and library engine |
    | Pre-Campaign-3 `main` | `origin/main` | `016c41dde` | `v0.8.0` + PR `#495` release stability docs (zero Rust diff vs `v0.8.0`) |
    | Block 0 foundation (control probe base for new modes) | PR `#496` (`codex/perf-campaign-3-foundation`) | `0ea0f9518` | **Identical `v0.8.0` engine** (`crates/fdu-core/src` and `crates/fdu/src` untouched) + Campaign 3 `perf_probe` modes (`graph-extract`, `graph-metadata`, `row-measures-type-mix`, `content-alternating-units`, `render-paths`, `render-long`) and CI-gated `performance-progress.md` |
    | Post-Tier-1 head | PR `#503` (`codex/perf-block-6-walk-query-watch`) | `e423147cc` | Cumulative tip of Blocks 0–6 (`H203`–`H223`; Block 6 measured engine `93bd69e5a` + review/CI fixes `e726cca0e`, `6afb3e9ee`, `e423147cc`). Use `origin/main` once `#496`–`#501`, `#503` merge |

    > [!IMPORTANT]
    > Build the Linux control `perf_probe` binary from Block 0 (`0ea0f9518`, or its merged
    > commit on `main`) when comparing the six probe modes added in Campaign 3
    > (`graph-extract`, `graph-metadata`, `row-measures-type-mix`,
    > `content-alternating-units`, `render-paths`, `render-long`). Block 0 touched zero
    > files under `crates/fdu-core/src` or `crates/fdu/src` (only
    > `crates/fdu-core/examples/perf_probe.rs` plus a 9-line `FDU_COUNTERS=1` wiring change
    > in `crates/fdu-py/src/lib.rs`), so its probe runs the exact `v0.8.0` engine.
    > For `perf_probe.v080-foundation-structure`, overlay post-Tier-1’s
    > `crates/fdu-core/examples/perf_probe.rs` onto that temporary `0ea0f9518` worktree
    > (Step A.1) so commits `d0ae84431` and `120d2c7ab`’s `graph_export` operational-vs-
    > coverage error classification applies to both control and candidate on trees with
    > parse/capped/unsupported files.
    > Build `fdu` CLI controls from tag `v0.8.0` (`d580ec93c`) for CLI peer and history
    > cells.

    ### Tier 1 Completed Work (macOS M1 Pro, internal APFS + external HFS+, `uncontrolled` desktop)

    **Next free IDs:** `exp-249`+, `H224`+.

    | Block | PR / Bead | Engine commit | Experiments & hypotheses | Key macOS M1 Pro verified results (paired vs prior layer) |
    | --- | --- | --- | --- | --- |
    | Block 0 | `#496` / `fdu-p7tw` | `0ea0f9518` | `exp-237`, `exp-238` | `v0.8.0` M1 baselines, CI-gated `performance-progress.md`, six new probe modes, loop fixes |
    | Block 1 | `#497` / `fdu-xgyv` | `114ce88f7` | `exp-239` (`H203`–`H205`) | `render-paths` −94.1% component / −23.3% wall; `render-long` −92.8% / −28.5%; `render-yaml` −28.2% component; `render-json` −21.1% / −5.7% wall; `warm-snapshot-load` −13.7% sys CPU |
    | Block 2 | `#498` / `fdu-61hd` | `669402b3a` | `exp-240` (`H206`–`H208`) | Cold content bytes allocated −91.7% to −95.2%; `markdown-prose` −10.2% wall / −46.5% user CPU; `text-prose` −7.7% / −46.8%; `code-sloc` −8.8% wall / −21.4% user CPU; `basic_request` −40.2% user CPU |
    | Block 3 | `#499` / `fdu-6dhc` | `dd7b440ba` | `exp-241`, `exp-242` (`H209`–`H211`) | `graph-extract` −76.6% wall on `fdu-v0.8.0-source` (`861 → 202 ms`, 4.27×) and −73.1% wall on 16,724-file `cargo-registry-src-frozen` (`32.3 → 8.9 s`, 3.61×, minor faults −39.3%, RSS bounded at `508.7 MiB`) |
    | Block 4 | `#500` / `fdu-rv4w`, `fdu-6kyn` | `1e7fe56d4` | `exp-243`, `exp-244` (`H212`–`H215`) | HW CRC-32C (`aarch64`/`x86_64`), zero-alloc `FileTypeId`, byte-keyed `PathSlotMap`, bulk O(D) `ContentIndex`: `all-units-cache-hit` −9.2% wall / −11.6% component / −6.0% RSS; `content-alternating-units` −12.0% wall / −14.0% component; `cold-snapshot-save` −11.8% component; `warm-snapshot-load` −5.4% component |
    | Block 5 | `#501` / `fdu-pekz`, `fdu-5d6e`, `fdu-xp09` | `a2e154b00` | `exp-245`, `exp-246` (`H216`–`H219`) | 96 B `Slot` + arena fit + lazy `unignored` + sorted `ExtTallyMap` + compact snapshot load + Q13 retirement: `warm-snapshot-load` −69.3% component / −18.7% wall / −48.3% RSS (`29.7 → 15.4 MiB`); `warm-revalidate` −10.0% wall / −35.8% RSS; `opened-discovery` −22.9% RSS (`104.5 → 80.4 MiB`); `cold-scan-index` −19.8% to −23.3% RSS; `all-units-cache-hit` −7.2% wall / −13.6% RSS |
    | Block 6 | `#503` / `fdu-izwj`, `fdu-ich9`, `fdu-xhge` | `93bd69e5a` (`e423147cc` tip) | `exp-247`, `exp-248` (`H220`–`H223`) | `row-measures-type-mix` −75.0% component (`100.7 → 25.2 ms`, 4.00×) / −18.7% wall / −43.4% RSS (`51.1 → 29.3 MiB`); `macos_bulk` borrowed listing −13.2% to −16.9% walk user CPU with flat RSS; 520-root `--child-roots` `roots-default-tree` −52.1% wall (`327.9 → 152.3 ms`, invol. ctx switches −91.3%) and `roots-summary` −54.7% wall (`305.5 → 137.2 ms`, invol. ctx switches −93.4%); zero-clone `watch_session::Session::report` |

    ### What Tier 2 Must Confirm on Linux

    1. **`x86_64` SSE4.2 hardware CRC-32C (`H212`, `fdu-6kyn`):** Apple Silicon only ran the
       `aarch64` `crc` path.
       Linux `x86_64` exercises `_mm_crc32_u64`/`_mm_crc32_u8` on snapshot save/load and
       content sidecar verification (confirm `cold-snapshot-save`, `warm-snapshot-load`, and
       `all-units-cache-hit`).
    2. **Warm per-unit content sidecars on glibc + ext4 (`fdu-j5jh`, `fdu-78q6`):** Blocks 4
       and 5 cut macOS `all-units-cache-hit` wall by ~16% cumulatively and RSS by ~19%.
       Verify whether the ~10% per-unit warm overhead (`fdu-j5jh`) is recovered on Linux,
       and inspect `FDU_COUNTERS=1` (`sidecar parse`, `sidecar candidate-map`,
       `sidecar apply`) to determine whether layer-3 sidecar redesign (`fdu-78q6`) still
       holds >10% headroom.
    3. **Multi-root worker pool (`H222`, `fdu-ich9`) with `linux_dents`:** Confirm
       `roots-default-tree` and `roots-summary` (`--child-roots`) speedup on Linux against
       `exp-221`’s `0.48 ms/root` baseline (`162.3 ms` over 272 crates).
    4. **Arena & `Slot` peak RSS under glibc (`H216`–`H219`):** Verify `warm-snapshot-load`,
       `warm-revalidate`, `cold-scan-index`, and `opened-discovery` peak RSS on Linux glibc
       malloc (size-class rounding and `M_MMAP_THRESHOLD` differ from macOS `libmalloc`).
    5. **Cold content (`H206`–`H208`), graph extraction (`H209`–`H211`), rendering
       (`H203`–`H204`), and unfiltered row measures (`H220`)** under quiet Linux execution.
    6. **Quiet-host evidence:** Tier 1 ran on an `uncontrolled` desktop.
       Tier 2 should run in `quiet` regime with `TRIALS=20` so results can back public
       release claims.

    ## 2. Linux Cloud Provisioning & Quiet-Host Verification

    ### Host Requirements

    - **Machine:** Isolated Linux `x86_64` (or `arm64`) instance, 4–8+ dedicated vCPUs, ≥16
      GiB RAM, local ext4/xfs NVMe SSD (avoid `tmpfs` RAM disks and network-backed FUSE/NFS
      mounts for builds and claim-grade real-tree measurements).
    - **User:** Non-root user strongly preferred so Unix permission-bit fixtures enforce
      `EACCES` natively. If forced to run inside a root container for measurement only, pass
      `FDU_TEST_ALLOW_NO_PERMISSION_BITS=1` to `make test` / `make check` locally (never to
      waive CI).
    - **Scratch layout:** Keep all controls, subjects, results, scratch, and Cargo target
      directories on local disk **outside** the repository checkout and **outside** every
      measured subject tree.
      Prefer `/var/tmp/fdu-tier2` (or a dedicated local NVMe volume) rather than `/tmp`,
      because many Linux cloud images mount `/tmp` as `tmpfs`:

    ```shell
    export TIER2_DIR=/var/tmp/fdu-tier2
    mkdir -p "$TIER2_DIR"/{controls,subjects,results,scratch,floor,history,tools}
    ```

    ### Pinned Toolchain Setup

    Versions must match `rust-toolchain.toml`, `Makefile` (`UV_MIN_VERSION := 0.12.1`), and
    `AGENTS.md`:

    ```shell
    # 1. Rust 1.100.0 (rust-toolchain.toml auto-selects it once installed) + cross-lint targets
    rustup toolchain install 1.100.0 --profile minimal --component clippy,rustfmt
    rustup target add \
      x86_64-apple-darwin \
      x86_64-pc-windows-msvc \
      i686-unknown-linux-gnu \
      x86_64-unknown-linux-musl \
      aarch64-unknown-linux-gnu

    # 2. Pinned uv (required by Makefile uv-version preflight for relative exclude-newer)
    curl -LsSf https://astral.sh/uv/0.12.1/install.sh | sh
    uv --version   # expect >= 0.12.1

    # 3. cargo-deny for make audit
    cargo install cargo-deny --locked --version 0.20.2

    # 4. System tools for perf-floor (parfloor.c), make check (node/npm), and profiling
    # Ubuntu/Debian example:
    # sudo apt-get update && sudo apt-get install -y build-essential git nodejs npm strace valgrind linux-tools-common
    ```

    Verify the checkout builds cleanly in an isolated worktree with its own
    `CARGO_TARGET_DIR`:

    ```shell
    git fetch origin
    git worktree add -b perf/tier-2-linux-validation "$TIER2_DIR/wt-tier2" origin/main
    # (Or branch from origin/codex/perf-block-6-walk-query-watch if PRs #496-#501 and #503 are still open.)
    cd "$TIER2_DIR/wt-tier2"
    export CARGO_TARGET_DIR="$TIER2_DIR/target-tier2"
    make uv-version perf-test
    ```

    ### Quiet-Host Preflight

    Check before every timed session.
    `PERF_HOST_REGIME=quiet` refuses to start above 25% host CPU busy and invalidates any
    sample exceeding 25%:

    ```shell
    nproc
    uptime                                    # expect load per core <= 0.25
    df -Th "$TIER2_DIR"                       # confirm local ext4/xfs NVMe, NOT tmpfs/FUSE/NFS
    free -h
    # Confirm 1-second CPU busy < 15% for 10 seconds before starting a quiet cell:
    vmstat 1 10
    ```

    If background maintenance (`unattended-upgrades`, `updatedb`, cloud telemetry) disturbs
    quiet cells, stop or pause them before timing.
    Never lower the harness’s 25% quiet gate.
    If `quiet` cannot hold, the only honest fallback is `PERF_HOST_REGIME=uncontrolled`
    (exploratory/discovery only, never quote-grade).
    Do **not** use `controlled-interactive` as a fallback on a noisy host:
    `controlled-interactive` enforces the same 25% quiet entry gate and then spawns
    synthetic background CPU workers (`benchmarks.realtree.load`) to simulate interactive
    contention on an otherwise quiet machine.
    `make perf-floor` accepts only `quiet` or `uncontrolled`.

    ### Reproducible Deciding Subjects

    Create frozen, writer-free subjects on local disk.
    Never write results, snapshots, or scratch inside any subject tree:

    ```shell
    # 1. Subject K: Linux v6.12 source WITH .git (exact match for index-suite.json K: ~92,474 entries, 358 .gitignore)
    git clone --depth 1 --branch v6.12 https://github.com/torvalds/linux.git "$TIER2_DIR/subjects/linux-v6.12"

    # 2. Subject K-nogit: Linux v6.12 source WITHOUT .git (~86,618 files, for SLOC peer comparisons vs scc/tokei)
    cp -a "$TIER2_DIR/subjects/linux-v6.12" "$TIER2_DIR/subjects/linux-v6.12-nogit"
    rm -rf "$TIER2_DIR/subjects/linux-v6.12-nogit/.git"

    # 3. Subject G: Generated 1M-entry balanced tree (exact match for index-suite.json G)
    #    benchmarks.generate create reserves <work-dir>/fdu-perf-<random>/ (run_root) and puts
    #    the actual 1M-entry tree at <run_root>/corpus (corpus_root). Verify run_root, time corpus_root.
    mkdir -p "$TIER2_DIR/subjects/balanced-1m-work"
    GEN_JSON="$(PYTHONDONTWRITEBYTECODE=1 PYTHONPATH=explorations \
      uv run --project explorations/benchmarks --frozen \
      python -m benchmarks.generate create --recipe balanced --entries 1000000 \
      --work-dir "$TIER2_DIR/subjects/balanced-1m-work")"
    BALANCED_1M_RUN_ROOT="$(printf '%s\n' "$GEN_JSON" | python3 -c 'import json,sys; print(json.load(sys.stdin)["run_root"])')"
    export BALANCED_1M_CORPUS="$(printf '%s\n' "$GEN_JSON" | python3 -c 'import json,sys; print(json.load(sys.stdin)["corpus_root"])')"
    PYTHONDONTWRITEBYTECODE=1 PYTHONPATH=explorations \
      uv run --project explorations/benchmarks --frozen \
      python -m benchmarks.generate verify --run-root "$BALANCED_1M_RUN_ROOT"

    # 4. Multi-language source tree for graph-extract (frozen copy of this repo without .git or target)
    git archive --format=tar HEAD | (mkdir -p "$TIER2_DIR/subjects/fdu-source" && tar -xf - -C "$TIER2_DIR/subjects/fdu-source")

    # 5. Directory-dense subject (>= 50k entries, ~8k-10k dirs) & multi-root crate store (>= 250 child dirs):
    #    - $TIER2_DIR/subjects/node-modules-dense: frozen npm dependency tree with >= 50,000 entries and ~8k-10k dirs
    #    - $TIER2_DIR/subjects/cargo-crates-frozen: frozen copy of $CARGO_HOME/registry/src/<index> containing ONLY
    #      crate directories at its top level (required for --child-roots)
    ```

    Register your subjects in the gitignored `explorations/benchmarks/subjects.local.json`,
    observe them into
    `docs/project/reports/nominated-subjects-$(uname -s | tr A-Z a-z)-$(uname -m).json`, and
    fingerprint **every** subject you will measure (including `cargo-crates-frozen` and
    `node-modules-dense`, because `make perf-compare` requires a matching
    `tree-<label>.json` baseline fingerprint):

    ```shell
    # Populate explorations/benchmarks/subjects.local.json (gitignored), then:
    make perf-subjects
    make perf-subjects-check

    for pair in \
      "linux-v6.12:$TIER2_DIR/subjects/linux-v6.12" \
      "linux-balanced-1m:$BALANCED_1M_CORPUS" \
      "fdu-source:$TIER2_DIR/subjects/fdu-source" \
      "cargo-crates-frozen:$TIER2_DIR/subjects/cargo-crates-frozen" \
      "node-modules-dense:$TIER2_DIR/subjects/node-modules-dense"
    do
      label="${pair%%:*}"
      path="${pair#*:}"
      [ -d "$path" ] || { echo "skip missing $label ($path)"; continue; }
      make perf-baseline \
        PERF_TREE="$path" PERF_LABEL="$label" \
        PERF_RESULTS="$TIER2_DIR/results"
    done
    ```

    ## 3. Phase A — Paired `v0.8.0` → Post-Tier-1 Linux Validation (`fdu-39qp`, `exp-249`+)

    Measure the cumulative Tier 1 improvement end-to-end on quiet Linux against the `v0.8.0`
    engine before starting new Linux-only optimizations.

    ### Step A.1 — Build Immutable Control Probes

    Build two control probes from Block 0 (`0ea0f9518`, untouched `v0.8.0` engine + all
    Campaign 3 probe modes) in a temporary worktree.
    Overlay post-Tier-1’s `crates/fdu-core/examples/perf_probe.rs` (only 17 lines changed
    since `0ea0f9518`, from `d0ae84431` and `120d2c7ab`) so `graph-extract` classifies
    parse/capped/unsupported files as coverage rather than operational errors on both
    control and candidate:

    ```shell
    POST_TIER1_COMMIT="$(git -C "$TIER2_DIR/wt-tier2" rev-parse HEAD)"
    git worktree add --detach "$TIER2_DIR/wt-v080-control" 0ea0f9518
    (
      cd "$TIER2_DIR/wt-v080-control"
      git show "$POST_TIER1_COMMIT":crates/fdu-core/examples/perf_probe.rs \
        > crates/fdu-core/examples/perf_probe.rs
      export CARGO_TARGET_DIR="$TIER2_DIR/target-control"
      make perf-probe-release PERF_PROBE_FEATURES="--no-default-features"
      cp "$CARGO_TARGET_DIR/release/examples/perf_probe" "$TIER2_DIR/controls/perf_probe.v080-foundation"
      make perf-probe-release PERF_PROBE_FEATURES="--features structure"
      cp "$CARGO_TARGET_DIR/release/examples/perf_probe" "$TIER2_DIR/controls/perf_probe.v080-foundation-structure"
    )
    git worktree remove --force "$TIER2_DIR/wt-v080-control"
    sha256sum "$TIER2_DIR"/controls/perf_probe.v080-foundation*
    ```

    ### Step A.2 — Run Solo Interleaved Paired Cells

    Run one cell at a time with nothing else active on the host (`TRIALS=20`,
    `PERF_HOST_REGIME=quiet`, `PERF_STAGE=discovery`). Split jobs by tier so each cell stays
    focused and fast:

    ```shell
    cd "$TIER2_DIR/wt-tier2"
    export CARGO_TARGET_DIR="$TIER2_DIR/target-tier2"

    # A.2.1 Metadata, snapshots, opened discovery, and unfiltered row measures on linux-v6.12
    make perf-compare \
      PERF_TREE="$TIER2_DIR/subjects/linux-v6.12" PERF_LABEL=linux-v6.12 \
      CONTROL="$TIER2_DIR/controls/perf_probe.v080-foundation" \
      JOBS="default-tree aggregate-summary cold-scan-index cold-snapshot-save warm-snapshot-load warm-revalidate opened-discovery row-measures-type-mix" \
      TRIALS=20 PERF_HOST_REGIME=quiet PERF_STAGE=discovery \
      PERF_RESULTS="$TIER2_DIR/results" PERF_SCRATCH="$TIER2_DIR/scratch" \
      NAME=exp-249-linux-tier1-metadata-snapshot-validation

    # A.2.2 Rendering suite on linux-v6.12
    make perf-compare \
      PERF_TREE="$TIER2_DIR/subjects/linux-v6.12" PERF_LABEL=linux-v6.12 \
      CONTROL="$TIER2_DIR/controls/perf_probe.v080-foundation" \
      JOBS="render-paths render-long render-json render-yaml" \
      TRIALS=20 PERF_HOST_REGIME=quiet PERF_STAGE=discovery \
      PERF_RESULTS="$TIER2_DIR/results" PERF_SCRATCH="$TIER2_DIR/scratch" \
      NAME=exp-250-linux-tier1-render-validation

    # A.2.3 Cold and warm content analysis (including per-unit sidecar jobs for fdu-j5jh / fdu-78q6)
    make perf-content-compare \
      PERF_TREE="$TIER2_DIR/subjects/linux-v6.12" PERF_LABEL=linux-v6.12 \
      CONTROL="$TIER2_DIR/controls/perf_probe.v080-foundation" \
      JOBS="content-basic code-sloc markdown-prose text-prose code-sloc-cache-hit document-cache-hit all-units-cache-hit content-alternating-units" \
      TRIALS=20 PERF_HOST_REGIME=quiet PERF_STAGE=discovery \
      PERF_RESULTS="$TIER2_DIR/results" PERF_SCRATCH="$TIER2_DIR/scratch" \
      NAME=exp-251-linux-tier1-content-validation

    # A.2.4 Code-structure graph extraction (--features structure) on fdu-source (and/or cargo-crates-frozen)
    make perf-compare \
      PERF_PROBE_FEATURES="--features structure" \
      PERF_TREE="$TIER2_DIR/subjects/fdu-source" PERF_LABEL=fdu-source \
      CONTROL="$TIER2_DIR/controls/perf_probe.v080-foundation-structure" \
      JOBS="graph-extract graph-metadata" \
      TRIALS=20 PERF_HOST_REGIME=quiet PERF_STAGE=discovery \
      PERF_RESULTS="$TIER2_DIR/results" PERF_SCRATCH="$TIER2_DIR/scratch" \
      NAME=exp-252-linux-tier1-graph-extract-validation

    # A.2.5 Multi-root worker pool (--child-roots) on frozen >=250-crate store
    make perf-compare \
      PERF_TREE="$TIER2_DIR/subjects/cargo-crates-frozen" PERF_LABEL=cargo-crates-frozen \
      CONTROL="$TIER2_DIR/controls/perf_probe.v080-foundation" \
      PERF_PROBE_ARGS="--child-roots" \
      JOBS="roots-default-tree roots-summary" \
      TRIALS=20 PERF_HOST_REGIME=quiet PERF_STAGE=discovery \
      PERF_RESULTS="$TIER2_DIR/results" PERF_SCRATCH="$TIER2_DIR/scratch" \
      NAME=exp-253-linux-tier1-multi-root-validation
    ```

    ### Step A.3 — Diagnostic Counter Check (`fdu-j5jh` & `fdu-78q6`)

    After timed runs finish, capture untimed `FDU_COUNTERS=1` breakdowns on
    `all-units-cache-hit` and `content-alternating-units` for both control and candidate to
    verify `sidecar parse`, `sidecar candidate-map`, and `sidecar apply` timings on Linux
    (pass `--no-oracle` when inspecting allocation counters so probe oracle walks are
    excluded):

    ```shell
    FDU_COUNTERS=1 "$CARGO_TARGET_DIR/release/examples/perf_probe" \
      all-units-seed --no-oracle --root "$TIER2_DIR/subjects/linux-v6.12" --snapshot "$TIER2_DIR/scratch/counters.fdu"
    FDU_COUNTERS=1 "$CARGO_TARGET_DIR/release/examples/perf_probe" \
      all-units-cache-hit --no-oracle --root "$TIER2_DIR/subjects/linux-v6.12" --snapshot "$TIER2_DIR/scratch/counters.fdu"
    FDU_COUNTERS=1 "$CARGO_TARGET_DIR/release/examples/perf_probe" \
      content-alternating-units --no-oracle --root "$TIER2_DIR/subjects/linux-v6.12" --snapshot "$TIER2_DIR/scratch/counters.fdu"
    ```

    - If `all-units-cache-hit` and `content-alternating-units` recover the ~10% per-unit
      warm overhead on Linux (matching macOS `exp-243`/`exp-246`), close `fdu-j5jh` citing
      the recorded Linux validation experiment.
    - Use the remaining `sidecar parse + apply` share of warm wall time to decide whether
      `fdu-78q6` enters Phase C.

    ### Step A.4 — Archive, Record, and Publish Validation Runs

    For every completed validation run, compress deterministically via `make perf-store`
    into the canonical evidence path
    (`docs/project/experiments/evidence/exp-NNN/run.json.gz`, never hand-gzip), pass that
    committed repo-relative `.json.gz` path as `--run` to `make perf-record`, and regenerate
    the ledger and progress views:

    ```shell
    make perf-store \
      RUN="$TIER2_DIR/results/run-exp-249-linux-tier1-metadata-snapshot-validation.json" \
      OUT="docs/project/experiments/evidence/exp-249/run.json.gz"
    # Then run make perf-record ARGS="--run docs/project/experiments/evidence/exp-249/run.json.gz ..."
    # (pre-register a validation hypothesis H224+ or record as validation), followed by:
    make perf-ledger
    make perf-report PREPARED=$(date +%Y-%m-%d)
    make docs-format
    make perf-evidence-check perf-ledger-check perf-report-check
    ```

    ## 4. Phase B — Floor Scoreboard (`fdu-z2h6`), Peer Comparisons (`fdu-pxb7`), & Linux Index (`fdu-iwmq`)

    ### B.1 — Fresh Linux Floor Scoreboard (`fdu-z2h6`)

    `make perf-floor` builds `parfloor.c` (`SYS_getdents64` + `statx` denominator) and
    measures each tier’s `×floor` ratio on Linux (passing `$BALANCED_1M_CORPUS`, never its
    outer run directory):

    ```shell
    make perf-floor \
      SUBJECTS="node-modules-dense=$TIER2_DIR/subjects/node-modules-dense linux-v6.12=$TIER2_DIR/subjects/linux-v6.12 linux-balanced-1m=$BALANCED_1M_CORPUS" \
      TRIALS=30 WARMUPS=3 PERF_HOST_REGIME=quiet \
      PERF_FLOOR_OUT="$TIER2_DIR/floor" \
      NAME=2026-12-post-tier1-linux
    ```

    Commit **both** the generated `.json` (or `.json.gz`) artifact and
    `docs/project/reports/scoreboard-<date>-linux-tree-floor.md` (zero personal paths,
    `common-doc-guidelines.md` footer), register the new entry in
    `explorations/benchmarks/standing-evidence.json` under `floor_scoreboards`, run
    `make perf-report` so `performance-progress.md` updates from the stale `2026-10-10`
    table, and close `fdu-z2h6`.

    ### B.2 — Peer Tool Comparisons (`fdu-pxb7`, `make perf-compare-tools`)

    Build immutable release CLI binaries for post-Tier-1 `fdu` (and `v0.8.0` if comparing
    releases side by side) outside the subject trees:

    ```shell
    make release
    cp "$CARGO_TARGET_DIR/release/fdu" "$TIER2_DIR/controls/fdu.tier1"
    ```

    Run metadata peer comparisons against `pdu`, `pdu-default`, `diskus`, `dust`, `gdu`,
    `dua`, `gnu-du`, and `ncdu` (`PERF_TOOL_CONTRACT=fdu-default-tree`, `TRIALS=20`,
    `PERF_HOST_REGIME=quiet`):

    ```shell
    make perf-compare-tools \
      PERF_TREE="$TIER2_DIR/subjects/linux-v6.12" PERF_LABEL=linux-v6.12 \
      PERF_TOOL_CONTROL="$TIER2_DIR/controls/fdu.tier1" \
      PERF_TOOL_CONTRACT=fdu-default-tree \
      TOOL_ARGS="--tool pdu=$(command -v pdu) --tool pdu-default=$(command -v pdu) --tool diskus=$(command -v diskus)" \
      TRIALS=20 WARMUPS=3 PERF_HOST_REGIME=quiet PERF_STAGE=discovery \
      STORAGE="local NVMe ext4" \
      PERF_TOOL_RESULTS="$TIER2_DIR/tools" \
      NAME=linux-v6.12-post-tier1-peers
    ```

    Repeat on `node-modules-dense` and `linux-balanced-1m`
    (`PERF_TREE="$BALANCED_1M_CORPUS"`, adding `dust`, `gdu`, `dua`, `gnu-du`, `ncdu` on
    `linux-balanced-1m`).

    Run SLOC peer comparisons against `scc` and `tokei` on `linux-v6.12-nogit` (both cold
    `fdu-code-no-ignore` and warm repeated `fdu-code-cached-no-ignore` to refresh the
    `docs/performance-measurements.md#source-line-counting` table):

    ```shell
    # Cold code analysis vs scc and tokei
    make perf-compare-tools \
      PERF_TREE="$TIER2_DIR/subjects/linux-v6.12-nogit" PERF_LABEL=linux-v6.12-nogit \
      PERF_TOOL_CONTROL="$TIER2_DIR/controls/fdu.tier1" \
      PERF_TOOL_CONTRACT=fdu-code-no-ignore \
      TOOL_ARGS="--tool scc-no-ignore=$(command -v scc) --tool tokei-no-ignore=$(command -v tokei)" \
      TRIALS=12 WARMUPS=3 PERF_HOST_REGIME=quiet PERF_STAGE=discovery \
      STORAGE="local NVMe ext4" \
      PERF_TOOL_RESULTS="$TIER2_DIR/tools" \
      NAME=sloc-linux-v6.12-post-tier1-cold

    # Warm cached code analysis vs scc and tokei
    make perf-compare-tools \
      PERF_TREE="$TIER2_DIR/subjects/linux-v6.12-nogit" PERF_LABEL=linux-v6.12-nogit \
      PERF_TOOL_CONTROL="$TIER2_DIR/controls/fdu.tier1" \
      PERF_TOOL_CONTRACT=fdu-code-cached-no-ignore \
      TOOL_ARGS="--tool scc-no-ignore=$(command -v scc) --tool tokei-no-ignore=$(command -v tokei)" \
      TRIALS=12 WARMUPS=3 PERF_HOST_REGIME=quiet PERF_STAGE=discovery \
      STORAGE="local NVMe ext4" \
      PERF_TOOL_RESULTS="$TIER2_DIR/tools" \
      NAME=sloc-linux-v6.12-post-tier1-cached
    ```

    Commit the tool-comparison `.json.gz` artifacts and Markdown report, register them in
    `explorations/benchmarks/standing-evidence.json` under `peer_comparisons`, and run
    `make perf-report` so `performance-progress.md` reflects the fresh Linux peer standing.

    ### B.3 — Linux Performance Index Phase 2 (`fdu-iwmq`)

    Follow
    [the Performance Index spec](../specs/active/plan-2026-10-05-fdu-performance-index.md)
    and `explorations/benchmarks/index-suite.json` (v1, anchor `reference_build: "v0.3.0"`).
    Build immutable Linux release binaries (`fdu` and `perf_probe` where supported) for all
    13 historical milestones **plus** `v0.8.0` and the post-Tier-1 build:

    | Label | Commit | Note |
    | --- | --- | --- |
    | `prework` | `b565882bd9f2` | Pre-work serial walker, no `.gitignore` |
    | `exp001` | `a0cc981da037` | H1 bounded parallel directory producer |
    | `exp022` | `b12272565d57` | H3+H26 macOS `getattrlistbulk` (control on Linux) |
    | `exp030` | `c9c91d9518ef` | H12+H9 bounded parallel reconciliation |
    | `exp101` | `5d7b86fe6d03` | H86 structural composite |
    | `v0.1.0` | `7cf7f1b4b399` | Release `v0.1.0` (`.gitignore` by default) |
    | `v0.2.0` | `6ec77163a8a1` | H160 no one-shot snapshot under `--cache auto` |
    | `v0.2.1` | `c16445757ce8` | H159, H161, H162, H163 |
    | `exp178` | `7c69e88a4610` | H171 bucketed `.gitignore` matching |
    | `exp180` | `956659de335e` | H172 exact transient tree tier |
    | `ebc06c78` | `ebc06c784378` | H180 walker trims, H169 Linux-native reader, H183 pre-checks |
    | `exp201` | `a356d4565b27` | H185, H186, H188, H189 |
    | `v0.3.0` | `17b23c198e14` | **Anchor (`reference_build`)** |
    | `v0.8.0` | `d580ec93c` | Shipped `v0.8.0` (pre-Campaign-3) |
    | `post-tier1` | post-Tier-1 HEAD | Campaign 3 Tier 1 (`H203`–`H223`) |

    > [!NOTE]
    > - For probe components (`warm-metadata`, `opened-root`), `history.py` requires
    >   **every** `--build LABEL=PATH` to also pass either `--probe LABEL=PATH` or
    >   `--without-probe LABEL` (for historical milestones that predate `perf_probe.rs`).
    > - Pass
    >   `--milestones docs/project/reports/performance-evidence/history/macos-linux-v6.12-internal.json`
    >   to copy per-build descriptions for the original 13 milestones, and add explicit
    >   milestone metadata (`short`, `commit`, `date`, `after_experiment`) for `v0.8.0` and
    >   `post-tier1` so `report_html.py` plots them on the experiment timeline.
    > - Preview each cell with `--plan` and `--check-only` before timing.
    >   For the three Linux code cells (`linux-code-internal`, `linux-multi-view-internal`,
    >   `linux-warm-content-code-internal`), inspect `--check-only` and register verified
    >   `code_totals` differences (e.g., `v0.3.0`’s `2ed3af9f` language-classifier change
    >   plus any intentional `v0.8.0` language additions) in
    >   `explorations/benchmarks/index-known-answers.json` before running timed trials.

    Time all **13 timed cells** (the 12th suite component, `memory`, is derived from peak
    RSS across the timed cells).
    For quote-grade eligibility, every cell requires `--trials 20`, `--warmups 3`,
    `--host-regime quiet` (or `controlled-interactive` on an initially quiet host with
    synthetic background load), and `--stage discovery` (never `exploratory`):

    | # | Component (`--component`) | `--job` (probe components only) | Tree | Output cell `--name` |
    | ---: | --- | --- | --- | --- |
    | 1 | `cold-cache` | — | K (`linux-v6.12`) | `linux-cold-cache-internal` |
    | 2 | `default-tree` | — | K (`linux-v6.12`) | `linux-default-tree-internal` |
    | 3 | `summary` | — | K (`linux-v6.12`) | `linux-summary-internal` |
    | 4 | `code` | — | K (`linux-v6.12`) | `linux-code-internal` |
    | 5 | `documents` | — | K (`linux-v6.12`) | `linux-documents-internal` |
    | 6 | `warm-content-code` | — | K (`linux-v6.12`) | `linux-warm-content-code-internal` |
    | 7 | `warm-content-documents` | — | K (`linux-v6.12`) | `linux-warm-content-documents-internal` |
    | 8 | `multi-view` | — | K (`linux-v6.12`) | `linux-multi-view-internal` |
    | 9 | `warm-metadata` | `cold-open-save` | K (`linux-v6.12`) | `linux-warm-metadata-cold-open-save-internal` |
    | 10 | `warm-metadata` | `warm-revalidate` | K (`linux-v6.12`) | `linux-warm-metadata-warm-revalidate-internal` |
    | 11 | `opened-root` | `opened-second-report` | K (`linux-v6.12`) | `linux-opened-root-opened-second-report-internal` |
    | 12 | `opened-root` | `delta-apply-large` | K (`linux-v6.12`) | `linux-opened-root-delta-apply-large-internal` |
    | 13 | `scale` | — | G (`$BALANCED_1M_CORPUS`) | `linux-balanced-1m-internal` |

    Example invocations (CLI cell and probe cell):

    ```shell
    # CLI component example (default-tree on K; for scale pass --root "$BALANCED_1M_CORPUS")
    PYTHONDONTWRITEBYTECODE=1 PYTHONPATH=explorations \
      uv run --project explorations/benchmarks --frozen \
      python -m benchmarks.realtree.history \
      --component default-tree \
      --root "$TIER2_DIR/subjects/linux-v6.12" --label linux-v6.12 \
      --build prework="$TIER2_DIR/history/bins/fdu-prework" \
      ... \
      --build v0.3.0="$TIER2_DIR/history/bins/fdu-v0.3.0" \
      --build v0.8.0="$TIER2_DIR/history/bins/fdu-v0.8.0" \
      --build post-tier1="$TIER2_DIR/controls/fdu.tier1" \
      --reference v0.3.0 \
      --milestones docs/project/reports/performance-evidence/history/macos-linux-v6.12-internal.json \
      --trials 20 --warmups 3 \
      --stage discovery --host-regime quiet \
      --storage "local NVMe ext4" \
      --output-dir "$TIER2_DIR/history/results" \
      --name linux-default-tree-internal

    # Probe component example (warm-metadata / warm-revalidate): pair every --build with --probe or --without-probe
    PYTHONDONTWRITEBYTECODE=1 PYTHONPATH=explorations \
      uv run --project explorations/benchmarks --frozen \
      python -m benchmarks.realtree.history \
      --component warm-metadata --job warm-revalidate \
      --root "$TIER2_DIR/subjects/linux-v6.12" --label linux-v6.12 \
      --build prework="$TIER2_DIR/history/bins/fdu-prework" --without-probe prework \
      ... \
      --build v0.3.0="$TIER2_DIR/history/bins/fdu-v0.3.0" --probe v0.3.0="$TIER2_DIR/history/bins/perf_probe-v0.3.0" \
      --build v0.8.0="$TIER2_DIR/history/bins/fdu-v0.8.0" --probe v0.8.0="$TIER2_DIR/history/bins/perf_probe-v0.8.0" \
      --build post-tier1="$TIER2_DIR/controls/fdu.tier1" --probe post-tier1="$CARGO_TARGET_DIR/release/examples/perf_probe" \
      --reference v0.3.0 \
      --milestones docs/project/reports/performance-evidence/history/macos-linux-v6.12-internal.json \
      --trials 20 --warmups 3 \
      --stage discovery --host-regime quiet \
      --storage "local NVMe ext4" \
      --output-dir "$TIER2_DIR/history/results" \
      --name linux-warm-metadata-warm-revalidate-internal
    ```

    Copy the 13 `<name>.json` and `<name>.run.json.gz` files into
    `docs/project/reports/performance-evidence/history/`, regenerate the evidence views with
    `make perf-report PREPARED=$(date +%Y-%m-%d)`, verify drift cleanliness with
    `make perf-report-check`, and inspect `docs/project/reports/performance-progress.md` and
    `docs/project/reports/performance-evidence/index.html` to confirm Linux cells appear and
    `unmeasured_platforms` clears.
    Note that `perf_index.py` currently projects separate `macOS` and `Linux` series; adding
    a combined 50/50 cross-platform composite line in `perf_index.py`, `report_html.py`, and
    `report_md.py` is part of closing `fdu-iwmq`.

    ## 5. Phase C — Linux-Only Optimization Queue (1-Hour Blocks, `H224`+)

    After Phases A and B establish exact Linux headroom and floor standing, run 1-hour
    optimization blocks (one hypothesis per block, pre-registered in `performance-loop.md`
    starting at `H224` and `exp-249`+ after Phase A’s IDs).
    Always profile (`perf`, `callgrind`, `strace -c`, `FDU_COUNTERS=1`) before editing code.

    | Priority | Item / Bead | Scope & mechanism | Pre-registration bar & cautions |
    | ---: | --- | --- | --- |
    | 1 | **`H197`** (`fdu-tzv3`) | **Parent-relative directory opens on glibc Linux (`openat(parent, name)`).** Already accepted on arithmetic in `exp-219` (`default-tree` −3.35% [−6.18%, −0.93%], `aggregate-summary` −5.06% [−6.10%, −1.76%] on `node-modules-dense`; prototype `d7cbfc71` on `claude/h197-relative-opens`). Port onto post-Tier-1 head. | **Must complete before shipping:** walk-level test that the fd budget (≤ ¼ soft `RLIMIT_NOFILE`, max 1,024) holds and falls back by path; test of a subtree renamed mid-walk; `make cross-lint` clean; re-measure quiet 20–100 pairs; write explicit complexity/unsafe review judgment (`403` lines, 3 `unsafe` blocks, held fds, rename semantics). |
    | 2 | **`H177`** (`fdu-6kvv`) | **Per-listing name arena for Linux `getdents64` detached listings (`linux_dents.rs` / `scan.rs`).** Copy child names into one `Vec<u8>` + fixed-size child records `(offset, len, kind, attrs, position)` per listing (Linux counterpart to macOS Block 6’s `H221`), allocating owned names only for entries retained by the consumer. | Target `default-tree --no-controls` on `node-modules-dense` and `linux-v6.12` (predicted wall −5% to −8%, user CPU −15% to −20%); `aggregate-summary` non-inferior; bound scratch retention and trim after each directory (macOS `H221` proved oversized per-worker scratch causes +8–12% peak RSS regressions). |
    | 3 | **`H170`** (`fdu-lz25`) | **Per-worker tally folding on Linux transient summary (`scan.rs`).** Fold summary tallies inside each walker and emit control-relevant facts only, eliminating cross-thread owned path allocations on `--no-controls` `aggregate-summary`. | Target `--no-controls` `aggregate-summary` on `linux-v6.12` and `linux-balanced-1m` (wall −3%+ with 95% CI below zero, peak RSS non-inferior, exact compact-vs-indexed differential parity). |
    | 4 | **`fdu-78q6`** (conditional) | **Layer-3 warm content sidecar layout/format (`H78`/`H92` class).** Only start if Phase A’s `FDU_COUNTERS=1` shows `sidecar parse + apply` still exceeds 10% of warm content wall time on Linux after Blocks 4 and 5. | Do **not** retry `H114`, `H115`, `H116`, or `H121`. Preserve atomic writes (`make atomic-writes`), CRC-32C fail-closed integrity, and exact cache identity checks. |
    | 5 | **`fdu-dmcv`** | **Pinned reads for concurrent `OpenedIndex` contention** ([the core efficiency & concurrency spec](../specs/active/plan-2026-11-30-fdu-core-efficiency-and-concurrency.md#1-reads-walk-a-pinned-version-not-the-lock); the standalone `plan-2026-11-30-fdu-pinned-reads.md` currently lives on unmerged branch `claude/fdu-read-guard`). Structurally shared 96-byte slot chunks so walking reports pin in O(entries/64) without holding the `RwLock` across commits. | Block 5 already shrunk `Slot` to 96 B and Block 6 (`H223`) eliminated `watch_session::Session::report`’s `Index::clone()`. Benchmark single-threaded overhead (non-inferior at +3%) alongside concurrent commit tail latency (`delta-apply-large` + concurrent report). |
    | 6 | **`fdu-pdne`** (`H93` / `H148`) | **Release-pipeline PGO adoption.** Already accepted on Linux in `exp-154` (`linux-v6.12` `cold-scan-index` −8.35%, `warm-revalidate` −8.15% wall). | Wire into release artifact pipeline only — not another exploratory screen. Changing release workflows requires explicit maintainer approval. |

    ### Linux Proven Dead Ends (Do Not Repeat)

    - Linux `io_uring` `statx` (`H71`)
    - Global `mimalloc` (`H74`, RSS +139% on aggregate tier)
    - Condvar `notify_all` / waiter-count wake tweaks (`H158`, `H181`, `exp-192`)
    - Consumer-only instruction cuts on 4-vCPU `TreeFold` when consumer is off the critical
      path (`H187`, `exp-200`)
    - Swapping parent-side directory `statx` for opened-fd `fstat` (`H179`, superseded by
      `H169` phase 1 removing glibc’s `fstat`)
    - Per-source `.gitignore` basename memo (`H190`, memory cost exceeds <2% wall ceiling)
    - `FxHash` on `ContentIndex::rollups` (`exp-104`) and 1-slot `derive_ext` memo
      (`exp-060`)

    ## 6. Phase D — Public Docs Refresh (`fdu-qmnh`) & Handoff Protocol

    ### Companion macOS Follow-Ups

    Tracked separately from Linux Tier 2 under `fdu-mqii`:

    - **`fdu-bkj2`:** Quiet 20-round macOS performance-index refresh (`--stage discovery`,
      including `v0.8.0` and `post-tier1`) to bring macOS history cells past `v0.3.0` and
      upgrade from exploratory to quote-grade.
    - **`fdu-9hdc`:** macOS `getattrlistbulk` floor scoreboard.

    ### Refreshing `README.md#speed` and `docs/performance-measurements.md`

    Only update public speed numbers once Phase B produces **quote-grade** Linux evidence
    (`quiet` or `controlled-interactive` host regime, `TRIALS >= 20` for metadata/index
    cells, non-`exploratory` stage, zero semantic mismatches):

    1. Update `docs/performance-measurements.md` with the new post-Tier-1/Tier-2 Linux
       throughput, SLOC, peer comparison, and `strace -c` tables, linking directly to the
       committed `.json.gz` artifacts and experiment records.
    2. Update `README.md#speed` to replace the stale `0.3.0`/`0.5.0`/`0.6.0` wording and
       historical peer table with the current Linux numbers.
       Remember the maintenance note in `README.md` lines 31–37: if speed wording changes,
       keep `crates/fdu/README.md`, `crates/fdu-py/README.md`,
       `crates/fdu/src/skills/SKILL.md`, `crates/fdu/src/cli.rs` (`--docs`),
       `tests/golden/cli-surface.tryscript.md`, and `tests/parity/deviations-python.diff`
       aligned (and if the tagline changes, also update `crates/fdu/Cargo.toml`,
       `crates/fdu-py/pyproject.toml`, and the GitHub repository description), then run
       `make test-golden` + `make parity-check`.
    3. Never raise or lower README throughput claims from an `uncontrolled` or `exploratory`
       cell.

    ### Standing Handoff Rules (Every Tier 2 PR)

    - **Two-Commit Protocol for accepted speed changes:** Commit 1 holds code and tests
      only; Commit 2 holds `make perf-store` gzipped run data, `make perf-record` artifact
      (`--commit` pointing at Commit 1), regenerated `make perf-ledger`, `make perf-report`,
      `make docs-format`, and updated hypothesis/runbook rows.
    - **Zero personal paths:** Never commit machine-specific home, user, or mounted-volume
      absolute paths.
    - **Full local gates before push:** Run `make check` and `make cross-lint` (plus
      `node --test scripts/check-admission-sites.test.mjs && node scripts/check-admission-sites.mjs`
      after any `scan.rs` change).
    - **Draft PRs, formal stacks, & independent review:** Open PRs as `--draft`. For
      dependent layers, link them as a formal GitHub stack via `gh stack link` (chained
      `--base` branches alone are not a formal stack; verify via
      `gh api repos/jlevy/fdu/stacks?pull_request=<N>`). Per `AGENTS.md`, bring lower layers
      forward with `git merge` (never `gh stack sync`, `gh stack rebase`, or force-push) and
      land layers with `gh stack merge <PR> --yes --merge`. Run per-layer independent
      reviews plus one top-layer stack assessment (`tbd shortcut review-github-pr` /
      `tbd shortcut stacked-prs`), posted as PR comments (not formal GitHub reviews), watch
      CI to 100% green, and update/close the relevant `tbd` beads + `tbd sync`.
    - **Merge boundary:** Never merge to `main` without explicit maintainer confirmation in
      the conversation (`github-merge: confirm-session`).

    <!-- This document follows common-doc-guidelines.md.
    See github.com/jlevy/practical-prose and review guidelines before editing.
    -->
  source: inline
labels:
  - handoff
  - performance
  - linux
  - campaign-3
dependencies: []
parent_id: is-01maj4g19tta17r73q5fysx3wk
created_at: 2026-12-23T19:04:20.799Z
updated_at: 2026-12-23T19:08:47.278Z
---
Self-contained Linux cloud agent handoff for Campaign 3 Tier 2 (Phases A-D, epic fdu-plyw). Retrieve the complete turnkey runbook via tbd show <id> --definition or docs/project/guides/performance-tier-2-linux-handoff.md.
