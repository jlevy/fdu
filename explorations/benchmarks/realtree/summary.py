"""Aggregate the experiment artifacts into one ledger report.

    python -m benchmarks.realtree.summary --out docs/project/reports/....md

Every number here is read back out of the committed experiment artifacts, never
retyped, so the report cannot drift from the record. The artifacts are the source of
truth; this is a view over them.

Reading them goes through the softschema CLI rather than a YAML parser. That keeps
the harness free of a YAML dependency, and more usefully it means the report is built
from *validated* payloads: an artifact that no longer matches the contract fails here
instead of quietly contributing a wrong row.

The compiled contract checks shape. The model behind it also checks that the record
agrees with itself -- that the verdict's headline is the figure its own results hold --
and every payload is passed through the model here, on the way in, so a regenerated
ledger or chart cannot launder a verdict the record does not support.
"""

from __future__ import annotations

import argparse
import json
import os
import re
import subprocess
import sys
import unicodedata
from pathlib import Path
from typing import Any, Dict, List, Mapping, Optional, Sequence

from pydantic import ValidationError

from benchmarks.atomic_write import write_text_atomic
from benchmarks.realtree import experiment as experiment_model

EXPERIMENTS_DIR = Path("docs/project/experiments")
DEFAULT_OUT = Path("docs/project/reports/report-2026-08-10-fdu-performance-experiments.md")

#: The pre-work commit every cumulative experiment measures against. An experiment whose
#: control is this binary re-measures the original baseline, which is what makes its
#: candidate value placeable on one absolute axis with the others — and what makes it,
#: and only it, a statement about the campaign as a whole.
BASELINE_COMMIT = "b565882"

#: Apparent-to-allocated ratio at which a subject is reported as sparse.
#:
#: Reading a hole costs nothing, so on a sparse tree per-file bookkeeping is a much
#: larger share of a content job than it will be on dense content and a percentage
#: measured there does not transfer: exp-064's subject is 22.6× by this measure and its
#: cold figure read −13.40% where a dense tree gave −2.38%. Two is the same margin the
#: evidence-scope plan proposes for calling two subjects materially different on
#: sparseness, and it is a first cut from three recorded cases rather than a derived
#: bound.
SPARSE_RATIO_THRESHOLD = 2.0

#: Metrics shown per experiment, and how to render them.
METRIC_COLUMNS = (
    ("wall_ns", "wall", "ms"),
    ("component_ns", "component", "ms"),
    ("cpu_ns", "cpu", "ms"),
    ("user_cpu_ns", "user", "ms"),
    ("system_cpu_ns", "system", "ms"),
    ("blocked_ns", "blocked", "ms"),
    ("peak_rss_bytes", "peak rss", "MiB"),
)

_DECISION_MARK = {
    "accepted": "✅ accepted",
    "rejected": "❌ rejected",
    "blocked": "⛔ blocked",
    "superseded": "↩︎ superseded",
    "in-progress": "⏳ in progress",
    "baseline": "📏 baseline",
}


class SummaryError(RuntimeError):
    """An experiment artifact could not be read or did not validate."""


def load_experiment_corpus(
    directory: Path,
) -> tuple[list[dict[str, Any]], list[dict[str, Any]]]:
    """Load both contracts and enforce a single experiment identifier namespace."""
    engine = []
    native = []
    for path in sorted(directory.glob("exp-*.md")):
        payload = _read(path)
        payload["_path"] = str(path)
        group = native if payload.get("kind") == "native-component" else engine
        group.append(payload)
    for warning in check_identifiers([*engine, *native]):
        print(f"warning: {warning}", file=sys.stderr)
    return engine, native


def load_experiments(directory: Path) -> List[Dict[str, Any]]:
    """Load experiments measured against an FDU engine tree."""
    engine, _native = load_experiment_corpus(directory)
    return engine


def check_identifiers(experiments: Sequence[Mapping[str, Any]]) -> List[str]:
    """Refuse to build a ledger whose experiment ids collide; warn on hypothesis reuse.

    Two campaigns running in parallel each numbered their experiments from the same
    next-free id, and nothing noticed until their branches met: until then each side's
    artifacts were internally consistent and individually valid. The ledger's
    "regenerated from artifacts, cannot drift" property is real but does not extend to
    identity, because two artifacts claiming one id are both validly formed. Only a
    check that reads the whole set can catch it, which is what this is.

    A duplicate id is fatal. Hypothesis reuse is only a warning, because the obvious
    stricter rule is wrong: a hypothesis is *supposed* to span experiments under
    different titles, which is how a claim gets carried through a cumulative run or
    confirmed on a second platform. `H31` spans twelve experiments in this record and
    every one of them is correct. What is worth flagging is the softer signal that the
    real collision left — one base number wearing several label spellings, as `H87` and
    `H87-fixed-worker-knee` did — since that is two campaigns talking past each other.
    It is a warning rather than an error because a base number wearing several
    spellings is not *always* the collision signature: it was how three deliberate
    `H86-*` sub-hypotheses were once written. Those were renumbered to H97-H99 when the
    real collision was found underneath them, so the committed record now generates
    warning-free, and `fdu-1xlb` turns the variant-spelling case fatal while leaving
    genuine reuse across experiments legal.
    """
    errors: List[str] = []

    by_id: Dict[str, List[str]] = {}
    for experiment in experiments:
        by_id.setdefault(str(experiment["id"]), []).append(Path(experiment["_path"]).name)
    for identifier, names in sorted(by_id.items()):
        if len(names) > 1:
            errors.append(
                f"experiment id {identifier} claimed by {len(names)} artifacts: "
                + ", ".join(sorted(names))
            )
    if errors:
        raise SummaryError(
            "identifier collision, so the ledger would misattribute evidence:\n  - "
            + "\n  - ".join(errors)
            + "\n Renumber the newer campaign's artifacts (id field, filename, and any "
            "cross-references) and regenerate."
        )

    spellings: Dict[str, Dict[str, List[str]]] = {}
    for experiment in experiments:
        for hypothesis in experiment.get("hypotheses") or []:
            label = str(hypothesis)
            base = re.match(r"(H\d+)", label)
            if not base:
                continue
            spellings.setdefault(base.group(1), {}).setdefault(label, []).append(
                str(experiment["id"])
            )
    warnings: List[str] = []
    for base, labels in sorted(spellings.items()):
        if len(labels) > 1:
            warnings.append(
                f"hypothesis {base} appears under {len(labels)} spellings: "
                + "; ".join(
                    f"`{label}` ({', '.join(sorted(ids))})" for label, ids in sorted(labels.items())
                )
            )
    return warnings


def _validator() -> List[str]:
    """The softschema command, pinned rather than resolved from the network.

    Every artifact is validated on the way into the ledger, so this runs once per
    experiment. Resolving `softschema@latest` each time made the ledger depend on a
    network fetch fifteen times per run — intermittently failing on a different file
    each time — and put an unpinned package execution back on a path the supply-chain
    policy had supposedly closed.

    Resolution order: the `SOFTSCHEMA` environment variable, then the binary beside the
    running interpreter, which is the frozen benchmarks venv when invoked through
    `make`.
    """
    override = os.environ.get("SOFTSCHEMA")
    if override:
        return override.split()
    candidate = Path(sys.executable).parent / "softschema"
    if candidate.is_file():
        return [str(candidate)]
    raise SummaryError(
        "softschema not found: run through `make perf-ledger`, or set SOFTSCHEMA"
    )


def _read(path: Path) -> Dict[str, Any]:
    completed = subprocess.run(
        [*_validator(), "validate", str(path)],
        capture_output=True,
        timeout=600,
    )
    stdout = completed.stdout.decode("utf-8", errors="replace")
    try:
        document = json.loads(stdout)
    except json.JSONDecodeError as error:
        stderr = completed.stderr.decode("utf-8", errors="replace").strip()
        raise SummaryError(
            f"{path}: softschema produced no JSON (exit {completed.returncode}): "
            f"{error}; stderr: {stderr[:400] or '(empty)'}"
        ) from error
    if document.get("outcome") != "valid":
        errors = document.get("structural", {}).get("errors") or []
        detail = "; ".join(str(item.get("message")) for item in errors[:3])
        raise SummaryError(f"{path}: artifact does not satisfy its contract: {detail}")
    # `values` is the payload already unwrapped from its envelope, so it is the
    # experiment itself rather than a mapping containing one.
    payload = document.get("values")
    if not isinstance(payload, dict) or "verdict" not in payload:
        raise SummaryError(f"{path}: no experiment payload")
    # Shape is settled; now the record has to agree with itself. This is the check the
    # drift gates cannot make: they prove the generated views match the record, and
    # regenerating makes them match whatever the record says. Only a comparison of the
    # record against its own measurements refuses a laundered headline.
    try:
        if payload.get("kind") == "native-component":
            from benchmarks.realtree import native_experiment

            if document.get("contract_id") != native_experiment.CONTRACT:
                raise SummaryError(f"{path}: wrong contract for a native component experiment")
            if document.get("structural", {}).get("ok") is not True:
                raise SummaryError(f"{path}: native component schema was not checked")
            validated = native_experiment.NativeComponentExperiment.model_validate(payload)
            payload = validated.model_dump(mode="json")
            native_experiment.verify_archived_experiment(payload)
        else:
            experiment_model.Experiment.model_validate(payload)
    except ValidationError as error:
        raise SummaryError(f"{path}: {model_error(error)}") from error
    except (OSError, ValueError) as error:
        raise SummaryError(f"{path}: {error}") from error
    return payload


def model_error(error: ValidationError) -> str:
    """One line per failure, without pydantic's framing, for a person to read."""
    messages: List[str] = []
    for item in error.errors():
        message = str(item.get("msg", ""))
        # A model validator's ValueError arrives as "Value error, <text>"; the text is
        # the part that says what is wrong.
        message = message.removeprefix("Value error, ")
        location = ".".join(str(part) for part in item.get("loc", ()))
        messages.append(f"{location}: {message}" if location else message)
    return "; ".join(messages) or "artifact does not satisfy its model"


def render(
    experiments: Sequence[Mapping[str, Any]],
    *,
    native_components: Sequence[Mapping[str, Any]] = (),
) -> str:
    lines: List[str] = []
    lines.append("# fdu Performance Experiment Ledger")
    lines.append("")
    lines.append(
        "Generated by `make perf-ledger` from the experiment artifacts in "
        "[docs/project/experiments/](../experiments/). Do not edit by hand."
    )
    lines.append("")
    lines.append(
        "Each experiment is one soft-schema artifact: validated YAML frontmatter "
        "carries the measured numbers, and the Markdown body carries the reasoning a "
        "schema cannot hold. This page rolls them up. For an experiment's full "
        "per-job, per-metric detail, follow its link."
    )
    lines.append("")
    lines.append(
        "How the numbers were produced, what each metric means, and the rule that "
        "decides whether a change is kept: "
        "[the performance loop guide](../guides/performance-loop.md)."
    )
    lines.append("")
    lines.append(
        "Absolute timings, every experiment's paired effect with its interval, and why "
        "the two must not be divided into each other: "
        "[the performance evidence report]"
        "(report-2026-08-20-fdu-performance-evidence.md)."
    )
    lines.append("")

    lines.extend(_headline(experiments))
    lines.extend(_conditions(experiments))
    lines.extend(_regimes(experiments))
    lines.extend(_index(experiments))

    lines.append("## The experiments")
    lines.append("")
    for experiment in experiments:
        lines.extend(_section(experiment))

    lines.extend(_absolute_timings(experiments))
    if native_components:
        lines.extend(_native_sections(native_components))

    lines.append("")
    lines.append("<!-- This document follows common-doc-guidelines.md.")
    lines.append("See github.com/jlevy/practical-prose and review guidelines before editing.")
    lines.append("-->")
    return "\n".join(lines) + "\n"


def _native_sections(experiments: Sequence[Mapping[str, Any]]) -> list[str]:
    """Show verified component metrics without feeding engine campaign summaries."""
    lines = [
        "## Native frontend component measurements",
        "",
        "These controlled exploratory comparisons measure the whole parser process, "
        "including startup, source reads, projection and verification.",
        "",
    ]
    for experiment in experiments:
        subject = experiment["subject"]
        method = experiment["method"]
        result = experiment["results"][0]
        host = subject["host"]
        source = Path(experiment["_path"]).name
        lines.extend((
            f"### {experiment['id']} {experiment['title']}",
            "",
            f"{subject['language']} on {host['system']} {host['arch']}, "
            f"{subject['files']:,} files and {subject['entities']:,} entities, "
            f"with {subject['zero_entity_files']:,} empty source projections. "
            f"{method['control']} and {method['candidate']} ran on a {method['host_regime']} host "
            f"with {method['os_cache']} source data.",
            "",
            f"Cell {result['cell_status']}. Invalid observations include "
            f"{result['invalid_samples']} timed and {result['invalid_warmups']} warmup samples. "
            f"[Experiment and raw evidence](../experiments/{source}).",
            "",
            "| Metric | Control median | Candidate median | Valid pairs | Paired change | 95% interval |",
            "| --- | ---: | ---: | ---: | ---: | --- |",
        ))
        for metric, label, unit in METRIC_COLUMNS:
            measured = result["metrics"].get(metric)
            if measured is None:
                continue
            scale = 1048576 if unit == "MiB" else 1000000
            def median(key: str) -> str:
                value = measured[key]
                return f"{value / scale:.3f} {unit}" if value is not None else "—"

            change = measured["change_pct"]
            low, high = measured["ci95_low_pct"], measured["ci95_high_pct"]
            change_text = f"{change:+.2f}%" if change is not None else "—"
            interval = f"[{low:+.2f}%, {high:+.2f}%]" if low is not None and high is not None else "—"
            lines.append(
                f"| {label} | {median('control_median')} | {median('candidate_median')} "
                f"| {measured['pairs']} | {change_text} | {interval} |"
            )
        lines.append("")
        stages = experiment.get("stage_evidence")
        if stages is not None:
            from benchmarks.realtree.native_experiment import STAGE_LABELS

            lines.extend((
                "#### Native stage wall and throughput",
                "",
                f"Cell {stages['cell_status']}. Each sample is one valid child ordinal: "
                f"the serial total over {stages['inner_rounds']} timed passes, each processing "
                f"the same {stages['source_bytes_per_round']:,} preloaded original source bytes. "
                "Inner passes are repeated work within a sample. Paired changes and 95% "
                "intervals describe stage wall; rates are medians of each child's "
                f"{stages['source_bytes_per_child']:,} bytes divided by that child's stage wall.",
                "",
                stages["wall_scope"] + ". " + stages["resource_scope"] + ".",
                "",
                "| Cumulative stage | Control wall | Candidate wall | Control MiB/s | Candidate MiB/s | Valid pairs | Paired wall change | 95% wall interval |",
                "| --- | ---: | ---: | ---: | ---: | ---: | ---: | --- |",
            ))
            for name, label in STAGE_LABELS.items():
                stage = stages["stages"][name]
                wall = stage["wall_ns"]
                rates = stage["throughput_mib_s"]
                values = []
                for arm in ("control", "candidate"):
                    value = wall[f"{arm}_median"]
                    values.append(f"{value / 1e6:.6f} ms" if value is not None else "—")
                for arm in ("control", "candidate"):
                    value = rates[f"{arm}_median"]
                    values.append(f"{value:,.3f}" if value is not None else "—")
                change = wall["change_pct"]
                low, high = wall["ci95_low_pct"], wall["ci95_high_pct"]
                values.extend((str(wall["pairs"]), f"{change:+.2f}%" if change is not None else "—",
                    f"[{low:+.2f}%, {high:+.2f}%]" if low is not None and high is not None else "—"))
                lines.append(f"| {label} | " + " | ".join(values) + " |")
            lines.append("")
    return lines


def _headline(experiments: Sequence[Mapping[str, Any]]) -> List[str]:
    """Render the latest comparison anchored to the original campaign baseline.

    Such an experiment measures one historical checkpoint against the pre-work baseline
    in one interleaved run. It is a cumulative statement about that checkpoint, not the
    current engine; later experiments use different controls and cannot be added to it.
    """
    latest = _campaign_headline(experiments)
    if latest is None:
        return []
    lines = ["## Latest Comparison Against the Original Baseline", ""]
    lines.append(
        f"{latest['id']} measured the changes present at that checkpoint against the "
        f"pre-work baseline in one interleaved run of "
        f"{latest['method']['trials']} paired trials. Later experiments below are "
        f"separate incremental comparisons; this table does not measure the current "
        f"engine."
    )
    lines.append("")
    lines.append("| job | before | after | change | 95% interval |")
    lines.append("| --- | ---: | ---: | ---: | --- |")
    for result in latest.get("results", []):
        entry = (result.get("metrics") or {}).get("wall_ns")
        if not entry:
            continue
        low, high = entry.get("ci95_low_pct"), entry.get("ci95_high_pct")
        lines.append(
            f"| `{result['job']}` "
            f"| {entry['control_median'] / 1e6:.0f} ms "
            f"| {entry['candidate_median'] / 1e6:.0f} ms "
            f"| **{entry['change_pct']:+.1f}%** "
            + (f"| [{low:+.1f}%, {high:+.1f}%] |" if low is not None else "| — |")
        )
    references = latest.get("reference_tools") or []
    if references:
        lines.append("")
        lines.append(
            "Third-party tools on the same tree, for calibration only — they answer a "
            "slightly different question with different guarantees, and never enter "
            "the accept rule: "
            + ", ".join(
                f"`{item['name']}` {item['wall_ns_median'] / 1e6:.0f} ms"
                for item in references
            )
            + "."
        )
    lines.append("")
    return lines


#: Tail spread at or above which a run's right tail is reported beside its median.
#:
#: The median is what the accept rule reads and the tail is what a user waits through,
#: and on the index tier those two have disagreed by a factor of three: fifteen
#: consecutive samples on a quiet host ran 456 ms to 1,489 ms while the median moved by
#: 4%. Campaign 2 pre-registers 1.5x as the target for its structural experiment, so
#: that is the line at which the number is worth a reader's attention.
TAIL_SPREAD_THRESHOLD = 1.5


def _tail_spread(entry: Optional[Mapping[str, Any]]) -> List[str]:
    """Say when a run's right tail is much worse than the median the verdict used.

    Rendered only past the threshold, and only for wall time, because that is the
    metric a person experiences. Below it the spread is noise about a quiet host and
    printing it every time would train readers to skip the line that matters.
    """
    if not entry:
        return []
    control = entry.get("control_p95_over_median")
    candidate = entry.get("candidate_p95_over_median")
    notable = [value for value in (control, candidate) if value is not None]
    if not notable or max(notable) < TAIL_SPREAD_THRESHOLD:
        return []

    def _ratio(value: Optional[float]) -> str:
        # One arm can lack the figure -- a zero median yields none -- and a missing
        # number should read as missing, not take the line down with it.
        return f"{value:.2f}x" if value is not None else "unrecorded"

    return [
        "",
        f"Wall-time tail: control p95 is {_ratio(control)} its median and candidate "
        f"{_ratio(candidate)}. The verdict above is on the median; a reader deciding "
        "whether this is faster to *use* should read the tail beside it.",
    ]


def _campaign_headline(
    experiments: Sequence[Mapping[str, Any]],
) -> Optional[Mapping[str, Any]]:
    """The most recent run that measured the current build against the pre-work binary.

    Selected by what an experiment *measured*, not by what it is called. The obvious
    rule — the last artifact with "cumulative" in its title — chose exp-054, which is
    titled "Validate the Linux campaign's cumulative effect on macOS" and whose control
    is `main at 26280e4`: the code as of that campaign, not the pre-work binary. The
    ledger then printed exp-054's `cold-scan-index` reading of +1.4% under the heading
    "measured against the pre-work baseline", where the campaign's own figure is
    exp-032's −54.5%. A generated view stating the opposite of its own evidence, in the
    first block a reader meets, is exactly the failure this record exists to prevent.

    A `baseline` decision is excluded because exp-000 *is* the baseline: it names the
    same commit as its control and has no candidate to compare against.
    """
    anchored = [
        item
        for item in experiments
        if BASELINE_COMMIT in str((item.get("method") or {}).get("control") or "")
        and str((item.get("verdict") or {}).get("decision") or "") != "baseline"
    ]
    return anchored[-1] if anchored else None


def _conditions(experiments: Sequence[Mapping[str, Any]]) -> List[str]:
    if not experiments:
        return []
    cumulative = _campaign_headline(experiments)
    anchor = cumulative or experiments[-1]
    subject = anchor["subject"]
    method = anchor["method"]
    heading = (
        "## Reproducing the cumulative comparison"
        if cumulative is not None
        else "## Reproducing this"
    )
    lines = [heading, ""]
    lines.append("**The tree.** Pinned by content, not by name.")
    lines.append("")
    lines.append(
        f"- Label `{subject['tree_label']}`, "
        f"{subject['tree_entries']:,} entries "
        f"({subject['tree_directories']:,} directories, "
        f"{subject['tree_files']:,} files, {subject['tree_symlinks']} symlinks), "
        f"max depth {subject['tree_max_depth']}."
    )
    allocated = subject.get("tree_allocated_bytes") or 0
    apparent = subject.get("tree_apparent_bytes") or 0
    density = ""
    # Apparent far above allocated means sparse files. It is not a curiosity: reading
    # a hole costs nothing, so per-file bookkeeping is a much larger share of a
    # content job here than it will be on dense content, and a percentage measured
    # on such a tree does not transfer. Say so where the number is quoted.
    if allocated and apparent / allocated >= SPARSE_RATIO_THRESHOLD:
        density = (
            f" — {apparent / allocated:.1f}x, so the files are largely sparse and "
            "per-file read cost is near zero"
        )
    lines.append(
        f"- {apparent / 2**30:.2f} GiB apparent, "
        f"{allocated / 2**30:.2f} GiB allocated{density}."
    )
    if subject.get("tree_engine_digest"):
        lines.append(
            f"- Content digest `{subject['tree_engine_digest']}` "
            "(`fdu-index-record-v1`). Two trees with this digest are the same tree "
            "in the same state."
        )
    lines.append(
        f"- Identified as `{subject['tree_root_id'][:16]}…`, the SHA-256 of its path. "
        "The path itself is deliberately not recorded."
    )
    # Identity tells a reader whether they have the same tree; only provenance tells
    # them how to get one. A section headed "Reproducing this" that omits the second
    # is offering verification and calling it reproduction.
    provenance = str(subject.get("tree_provenance") or "").strip()
    if provenance:
        if subject.get("tree_reconstructible"):
            lines.append(
                f"- Rebuild it with {provenance}. Expect the counts, sizes and depth "
                "above to match and the digest not to: that digest binds inode, "
                "device and timestamps, which no regeneration reproduces."
            )
        else:
            lines.append(
                f"- Not reconstructible: {provenance} "
                "Re-running this comparison needs a fresh subject and a fresh control."
            )
    else:
        lines.append(
            "- Provenance unrecorded, so this tree cannot be obtained again. The "
            "numbers stand as evidence about it; nobody else can re-run them."
        )
    lines.append("")
    lines.append("**The machine.**")
    lines.append("")
    core_detail = ""
    if subject.get("host_performance_cores"):
        core_detail = (
            f" ({subject['host_performance_cores']} performance, "
            f"{subject['host_efficiency_cores']} efficiency)"
        )
    machine = [subject["host_cpu"]]
    if subject.get("host_arch"):
        machine.append(subject["host_arch"])
    machine.append(f"{subject['host_cores']} logical cores{core_detail}")
    if subject.get("host_memory_bytes"):
        machine.append(f"{subject['host_memory_bytes'] / 2**30:.0f} GiB RAM")
    lines.append("- " + ", ".join(machine) + ".")
    lines.append(f"- {subject['host_system']}, {subject['filesystem']} filesystem.")
    if method.get("toolchain"):
        lines.append(f"- Built with {method['toolchain']}, `{method['build_profile']}` profile.")
    lines.append(
        f"- OS page cache: {subject['os_cache']}. Dropping it needs root, so runs "
        "that did not ask for that say so rather than implying a cold disk."
    )
    lines.append("")
    mutated = [item["id"] for item in experiments if item["subject"]["tree_mutated_during_run"]]
    if mutated:
        lines.append(
            f"**The tree changed mid-run for {', '.join(mutated)}; those numbers are "
            "not comparable.**"
        )
    else:
        lines.append(
            "Every run fingerprinted the tree before and after and confirmed it "
            "unchanged, and every trial's engine digest was checked against an "
            "independent oracle."
        )
    lines.append("")
    return lines


def _regimes(experiments: Sequence[Mapping[str, Any]]) -> List[str]:
    """Which measurement regimes this evidence actually covers.

    A result is evidence about the regime it was measured in, and the ledger is where a
    reader finds out which that was.  Stating the coverage in hand-written prose puts it
    one edit behind the artifacts from the moment a new regime lands, so it is derived
    here instead: the artifacts already carry platform, host, and cache state, and this
    only counts them.
    """
    if not experiments:
        return []
    counts: Dict[tuple, int] = {}
    for experiment in experiments:
        subject = experiment["subject"]
        platform = ", ".join(
            part for part in (subject.get("host_system"), subject.get("filesystem")) if part
        )
        regime = (
            platform or "unrecorded",
            subject.get("host_virtualization") or "unrecorded",
            subject.get("os_cache") or "unrecorded",
        )
        counts[regime] = counts.get(regime, 0) + 1

    lines = ["## Regime coverage", ""]
    lines.append(
        "Every artifact records the regime it measured. This table is counted from "
        "them rather than written by hand, so it cannot fall behind the evidence. "
        "Which tuning constants that evidence supports, and which are inherited "
        "without it, is in "
        "[the platform tuning guide](../guides/platform-tuning.md)."
    )
    lines.append("")
    lines.append("| platform | host | cache state | experiments |")
    lines.append("| --- | --- | --- | ---: |")
    for regime, count in sorted(counts.items(), key=lambda item: (-item[1], item[0])):
        platform, host, cache = regime
        lines.append(f"| {platform} | {host} | {cache} | {count} |")
    lines.append("")
    if len(counts) == 1:
        total = sum(counts.values())
        lines.append(
            f"All {total} experiments share one regime, so every number here is "
            "evidence about that regime and about no other. A constant chosen from "
            "them is portable only where a second measurement says it is."
        )
        lines.append("")
    return lines


def _index(experiments: Sequence[Mapping[str, Any]]) -> List[str]:
    lines = [
        "## Every experiment, including the failures",
        "",
        "The rejected ones are the reusable part: they stop the next person spending a "
        "day on a dead end.",
        "",
        "| # | experiment | tests | primary job | change | verdict |",
        "| --- | --- | --- | --- | ---: | --- |",
    ]
    for experiment in experiments:
        verdict = experiment["verdict"]
        change = verdict.get("change_pct")
        lines.append(
            f"| {experiment['id'].removeprefix('exp-')} "
            f"| [{experiment['title']}](#{_anchor(experiment)}) "
            f"| {', '.join(experiment['hypotheses']) or '—'} "
            f"| `{verdict['primary_job']}` "
            f"| {f'{change:+.1f}%' if change else '—'} "
            f"| {_DECISION_MARK.get(verdict['decision'], verdict['decision'])} |"
        )
    lines.append("")
    return lines


def _section(experiment: Mapping[str, Any]) -> List[str]:
    verdict = experiment["verdict"]
    method = experiment["method"]
    is_baseline = verdict["decision"] == "baseline"
    # A baseline usually measures one build against itself and has one value per metric.
    # One that compares two builds -- an end-to-end or release cell -- decides nothing
    # but has a change, and printing only its control would state the old build's time
    # as the whole record.
    one_build = not experiment_model.compares_two_builds(experiment)
    lines = [f"### {experiment['id']} — {experiment['title']}", ""]
    lines.append(
        f"{_DECISION_MARK.get(verdict['decision'], verdict['decision'])} "
        f"· {experiment['date']} "
        f"· {', '.join(experiment['hypotheses']) or 'no hypothesis id'}"
        + (f" · commit `{verdict['commit']}`" if verdict.get("commit") else "")
    )
    lines.append("")
    if not one_build:
        lines.append(f"Control: {method['control']}")
        lines.append("")
        lines.append(f"Candidate: {method['candidate']}")
        lines.append("")

    # The primary job in full, since that is what the decision rests on. Every other
    # job gets one line, and the artifact has the complete detail for all of them.
    primary = next(
        (r for r in experiment.get("results", []) if r["job"] == verdict["primary_job"]),
        None,
    )
    if primary and primary.get("metrics"):
        lines.append(
            f"**`{primary['job']}`** ({primary['start_state']} start) — "
            + (
                "measured"
                if one_build
                else "the comparison it measured"
                if is_baseline
                else "the comparison the verdict rests on"
            )
        )
        lines.append("")
        if one_build:
            lines.append("| metric | value |")
            lines.append("| --- | ---: |")
        else:
            lines.append("| metric | control | candidate | change | 95% interval |")
            lines.append("| --- | ---: | ---: | ---: | --- |")
        for key, label, unit in METRIC_COLUMNS:
            entry = primary["metrics"].get(key)
            if not entry:
                continue
            if one_build:
                lines.append(f"| {label} ({unit}) | {_value(entry['control_median'], unit)} |")
                continue
            low, high = entry.get("ci95_low_pct"), entry.get("ci95_high_pct")
            lines.append(
                f"| {label} ({unit}) "
                f"| {_value(entry['control_median'], unit)} "
                f"| {_value(entry['candidate_median'], unit)} "
                f"| {entry['change_pct']:+.2f}%{_mark(low, high)} "
                + (f"| [{low:+.2f}%, {high:+.2f}%] |" if low is not None else "| — |")
            )
        lines.extend(_tail_spread(primary["metrics"].get("wall_ns")))
        lines.append("")

    others = [
        r
        for r in experiment.get("results", [])
        if r["job"] != verdict["primary_job"] and (r.get("metrics") or {}).get("wall_ns")
    ]
    if others:
        summaries = []
        for result in others:
            entry = result["metrics"]["wall_ns"]
            if one_build:
                summaries.append(
                    f"`{result['job']}` {entry['control_median'] / 1e6:.0f} ms"
                )
            else:
                summaries.append(
                    f"`{result['job']}` {entry['change_pct']:+.1f}%"
                    + _mark(entry.get("ci95_low_pct"), entry.get("ci95_high_pct"))
                )
        lines.append("Other jobs, wall time: " + ", ".join(summaries) + ".")
        lines.append("")

    rejected = sum(r.get("invalid_samples", 0) for r in experiment.get("results", []))
    if rejected:
        lines.append(
            f"**{rejected} samples rejected by the independent oracle. Those jobs "
            "prove nothing.**"
        )
        lines.append("")

    if not is_baseline:
        complexity = experiment["complexity"]
        cost = [f"{complexity['lines_changed']} lines"]
        cost.append(
            "dependencies: " + ", ".join(complexity["new_dependencies"])
            if complexity.get("new_dependencies")
            else "no new dependencies"
        )
        if complexity.get("new_unsafe_blocks"):
            cost.append(f"{complexity['new_unsafe_blocks']} unsafe blocks")
        for mode in complexity.get("new_failure_modes") or []:
            cost.append(f"new failure mode: {mode}")
        lines.append(f"Cost to carry: {'; '.join(cost)}.")
        lines.append("")
        if complexity.get("notes"):
            lines.append(complexity["notes"])
            lines.append("")

    reason = verdict["reason"].rstrip()
    punctuation = "" if reason.endswith((".", "!", "?")) else "."
    lines.append(f"**{verdict['decision'].capitalize()}:** {reason}{punctuation}")
    lines.append("")
    name = Path(experiment["_path"]).name
    lines.append(f"Full record: [`{name}`](../experiments/{name})")
    lines.append("")
    return lines


def _absolute_timings(experiments: Sequence[Mapping[str, Any]]) -> List[str]:
    """Every experiment's primary job in milliseconds, grouped by subject and regime.

    The tables above answer "did it help", which is a ratio and needs no units. This one
    answers "how long did it take", which the record has always held — every artifact
    carries control and candidate wall medians in nanoseconds — but which nothing
    surfaced, so reading a wall time meant opening artifacts one at a time.

    Grouped by subject and regime rather than listed flat, because an absolute time is
    only comparable within one tree on one machine: the same accepted change reads as
    850 ms or 4.2 s depending on which corpus it ran against, and a single ordered list
    invites exactly the cross-subject comparison the loop forbids.
    """
    rows: Dict[tuple, List[tuple]] = {}
    for experiment in experiments:
        subject = experiment["subject"]
        primary = next(
            (
                result
                for result in experiment.get("results", [])
                if result["job"] == experiment["verdict"]["primary_job"]
            ),
            None,
        )
        entry = ((primary or {}).get("metrics") or {}).get("wall_ns")
        if not entry:
            continue
        platform = ", ".join(
            part for part in (subject.get("host_system"), subject.get("filesystem")) if part
        )
        group = (
            f"{subject['tree_label']} ({subject['tree_entries']:,} entries)",
            platform or "unrecorded",
            subject.get("host_virtualization") or "unrecorded",
            subject.get("os_cache") or "unrecorded",
        )
        rows.setdefault(group, []).append(
            (
                str(experiment["id"]),
                str(experiment["title"]),
                str(primary["job"]),
                entry.get("control_median"),
                entry.get("candidate_median"),
                entry.get("change_pct"),
                str(experiment["verdict"]["decision"]),
                not experiment_model.compares_two_builds(experiment),
            )
        )

    if not rows:
        return []

    lines = ["## Absolute timings", ""]
    lines.append(
        "What each experiment's primary job actually cost, in milliseconds, for the "
        "runs above. Read within a block and never across one: an absolute time "
        "describes one tree on one machine in one cache state, so the same change "
        "reads differently against a different corpus."
    )
    lines.append("")
    lines.append(
        "A baseline that measures one build against itself shows one value, because it "
        "measures a state rather than a change."
    )
    lines.append("")
    for group in sorted(rows, key=lambda item: (-len(rows[item]), item[0])):
        subject_label, platform, host, cache = group
        lines.append(f"### {subject_label} — {platform}, {host}, {cache}")
        lines.append("")
        lines.append("| # | experiment | job | before | after | change | verdict |")
        lines.append("| --- | --- | --- | ---: | ---: | ---: | --- |")
        for identifier, title, job, control, candidate, change, decision, one_build in rows[
            group
        ]:
            before = f"{control / 1e6:,.1f}" if control is not None else "—"
            after = "—" if one_build or candidate is None else f"{candidate / 1e6:,.1f}"
            delta = "—" if one_build or change is None else f"{change:+.1f}%"
            lines.append(
                f"| {identifier.removeprefix('exp-')} | {title} | `{job}` "
                f"| {before} | {after} | {delta} "
                f"| {_DECISION_MARK.get(decision, decision)} |"
            )
        lines.append("")
    return lines


def _mark(low: Any, high: Any) -> str:
    """Annotate a change with what its interval supports.

    The old renderer printed "(n.s.)" for everything the one-sided accept rule
    rejected, which labelled measured regressions as statistically silent. Derived
    from the interval so pre-split artifacts render correctly too.
    """
    if low is None or high is None:
        return " (n.s.)"
    if high < 0:
        return ""
    if low > 0:
        return " (regression)"
    return " (n.s.)"


def _value(value: float, unit: str) -> str:
    if unit == "ms":
        return f"{value / 1e6:.1f}"
    if unit == "MiB":
        return f"{value / 2**20:.1f}"
    return f"{value:,.0f}"


def _anchor(experiment: Mapping[str, Any]) -> str:
    """The id GitHub gives the experiment's section heading, so an index row jumps to it.

    GitHub's rule (github-slugger): lowercase the heading's text, drop every character that
    is not a letter, mark, number, connector punctuation such as `_`, space, or hyphen, and
    turn each space into a hyphen. Hyphens and underscores stay; dropping them, as this
    once did, linked every row to an id no heading had (fdu-tokp).
    """
    text = f"{experiment['id']} — {experiment['title']}".lower()
    kept = [
        character
        for character in text
        if character in " -"
        or unicodedata.category(character)[0] in "LMN"
        or unicodedata.category(character) == "Pc"
    ]
    return "".join(kept).replace(" ", "-")


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser(prog="benchmarks.realtree.summary", description=__doc__)
    parser.add_argument("--experiments", type=Path, default=EXPERIMENTS_DIR)
    parser.add_argument("--out", type=Path, default=DEFAULT_OUT)
    arguments = parser.parse_args(list(argv))

    try:
        experiments, native = load_experiment_corpus(arguments.experiments)
    except SummaryError as error:
        print(f"error: {error}", file=sys.stderr)
        return 1
    if not experiments and not native:
        print("no experiment artifacts found", file=sys.stderr)
        return 1
    arguments.out.parent.mkdir(parents=True, exist_ok=True)
    write_text_atomic(arguments.out, render(experiments, native_components=native), encoding="utf-8")
    print(f"wrote {arguments.out} from {len(experiments) + len(native)} experiments", file=sys.stderr)
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
