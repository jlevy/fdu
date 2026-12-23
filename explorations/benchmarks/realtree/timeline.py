"""Project the experiment artifacts into the dataset a chart can be drawn from.

    python -m benchmarks.realtree.timeline --out <path.json>

The ledger answers "what happened in experiment N". This answers the two questions a
ledger cannot: *how fast is it, in milliseconds*, and *how did that number move over the
whole campaign*. Both are read back out of the same validated artifacts the ledger uses,
so neither can drift from the record.

Three facts about the evidence shape everything here, and getting any of them wrong
produces a chart that looks fine and lies.

**A paired change is not the ratio of the two medians.** Every experiment interleaves
control and candidate trials, and `change_pct` is the median of the paired differences.
The stored `control_median` and `candidate_median` are marginal medians of each arm.
Under host drift these disagree — in this record 21% of metric entries differ by more
than two percentage points and some differ in sign, exp-005's `cold-scan-index` reading
+2.8% by ratio and -3.9% paired. The paired figure is the one that controls for drift
and the one every verdict rests on. So the two are carried separately and a reader is
never invited to derive one from the other.

**Absolute values are only comparable within a subject.** Twenty-three distinct trees
were measured, on two platforms, across three orders of magnitude of scale. Absolute
milliseconds mean something against the tree they were measured on and nothing across
trees, which is why `per_entry_ns` is derived too: normalised that way the campaign's
own subjects agree closely, and a genuinely different workload stops hiding inside an
average.

**A re-measured baseline is the error bar.** Four cumulative experiments re-measured the
same pre-work binary on the same tree at different times. Their spread — 8% on
`cold-scan-index`, 35% on `cold-scan-producer` — is the honest uncertainty on any
cross-run absolute comparison, so it is computed and published rather than left for a
reader to assume away.
"""

from __future__ import annotations

import argparse
import gzip
import json
import re
import sys
from pathlib import Path
from typing import Any, Dict, List, Mapping, Optional, Sequence

from benchmarks.atomic_write import write_text_atomic
from benchmarks.realtree import summary
from benchmarks.realtree.experiment import compares_two_builds, kept_arm
from benchmarks.realtree.history import check_cells
from benchmarks.realtree.perf_index import (
    SUITE_PATH,
    load_suite,
    project_index,
    reference_key,
    unmapped_jobs,
)
from benchmarks.realtree.summary import (
    BASELINE_COMMIT,
    EXPERIMENTS_DIR,
    SummaryError,
)

#: Where history cells live: one summary per cell, each timing a series of fdu releases
#: interleaved in one session on one fixed tree. The raw harness run sits beside it.
HISTORY_DIR = EXPERIMENTS_DIR.parent / "reports" / "performance-evidence" / "history"
STANDING_EVIDENCE_PATH = Path("explorations/benchmarks/standing-evidence.json")
CORE_CARGO_TOML = Path("crates/fdu-core/Cargo.toml")

#: Emitted alongside the data so a consumer can tell which projection it holds.
DATASET_VERSION = "fdu.performance.timeline/1"

#: A change has to beat this to be kept. Mirrors `ledger.ACCEPT_THRESHOLD_PCT`; imported
#: rather than redefined would couple the chart to the accept rule's module, and the
#: number is part of what the chart draws, so it is stated here and asserted equal.
ACCEPT_THRESHOLD_PCT = -3.0

#: Metrics carried through to the dataset, with the unit each is rendered in.
METRICS = {
    "wall_ns": "ns",
    "component_ns": "ns",
    "cpu_ns": "ns",
    "user_cpu_ns": "ns",
    "system_cpu_ns": "ns",
    "blocked_ns": "ns",
    "peak_rss_bytes": "bytes",
}

#: A tree built by one of these generators is generated, whatever it is labelled.
#:
#: `tree_provenance` is the general answer and needs no list, which is why it is checked
#: first. The list below covers the artifacts recorded before that field existed, and
#: those whose provenance describes a generated tree without naming a generator.
#:
#: There are two generators. `gen_tree.py` is the spike script behind the early Linux
#: index-tier trees; `benchmarks.generate` is the corpus generator whose `balanced`
#: recipe builds the million-entry tree both tool comparisons run on. The page drew the
#: second as a real subject on both platforms while only the first was named here.
TREE_GENERATORS = ("gen_tree.py", "benchmarks.generate")

#: Subjects that are not a sample of ordinary work and must never be averaged with one.
#:
#: `adaptive-fast-slow-100k` interleaves fast and slow directories deliberately to make
#: an adaptive worker policy fail; it costs about 18 µs per entry where a real tree of
#: the same age costs 5. Left unmarked it would read as a catastrophic regression on the
#: normalised axis rather than as the adversarial probe it is.
#:
#: `meta450k`, `vm450k` and `spike-15977` are `gen_tree.py` trees too — the whole Linux
#: index-tier record and exp-064's content-tier subject — and were missing from this
#: list while it was maintained by hand, so every generated Linux subject was averaged
#: with the real ones on the normalised axis. That is the same mistake the floor report
#: measured at about 15 points of fdu's distance from the floor, made by the page that
#: exists to report it.
#:
#: `linux-450k` shows the provenance check is not complete either. exp-103's tree came
#: from the corpus generator, and its provenance names the recipe ("Generated balanced
#: recipe, ...") rather than a script, so only this list marks it.
SYNTHETIC_SUBJECTS = {
    "adaptive-fast-slow-100k",
    "diagnostics-overhead",
    "generated-markdown-2000",
    "linux-450k",
    "meta450k",
    "spike-15977",
    "threshold-boundary-2x",
    "vm450k",
}

class TimelineError(RuntimeError):
    """The artifacts could not be projected into a coherent dataset."""


def is_synthetic(subject: Mapping[str, Any]) -> bool:
    """Whether a subject was generated rather than observed.

    Asked of the recorded provenance first, because that is a property of the run and
    cannot fall behind: a recipe naming the generator describes a generated tree. The
    label set is the fallback for the artifacts recorded before `tree_provenance`
    existed, and for a provenance that names a recipe rather than a generator; a
    hand-maintained set is exactly why this needed fixing — three `gen_tree.py`
    subjects were never added to it.
    """
    provenance = str(subject.get("tree_provenance") or "")
    if any(generator in provenance for generator in TREE_GENERATORS):
        return True
    return str(subject.get("tree_label") or "") in SYNTHETIC_SUBJECTS


def platform_of(subject: Mapping[str, Any]) -> str:
    """Which platform family a subject was measured on."""
    system = str(subject.get("host_system") or "")
    if system.startswith("Darwin"):
        return "macOS"
    if system.startswith("Linux"):
        return "Linux"
    return system.split()[0] if system else "unknown"


def kept_variant(verdict: Mapping[str, Any]) -> Optional[str]:
    """Which measured arm remained in the product after the verdict.

    Read from the record, through the one derivation the contract owns
    (:func:`benchmarks.realtree.experiment.kept_arm`). It used to be derived here from
    the decision alone, with a hand-maintained `CLAIM_ONLY_EXPERIMENTS` set for the
    experiments the derivation got wrong -- and that set had to be remembered every time
    an accepted arm did not ship or a rejected one did. Seven such experiments were
    mislabelled across two branches before the page drew a build-profile screen the
    release never adopted as the product's current cost. Now `verdict.kept` states it,
    the model validates it, and this reads it.

    `None` when the record says `neither`: a verdict that decided a claim about code
    which ships regardless has no arm on the product's axis.
    """
    return kept_arm(verdict)


def subject_family(subject: Mapping[str, Any]) -> str:
    """The tree *path*, measured repeatedly over the campaign.

    Coarser than :func:`subject_key` on purpose. The flagship subject is one working
    directory that was re-measured for six days while ordinary work went on inside it,
    so it gained 413 entries — 0.7% — between the first campaign and the third. Those
    are strictly different trees and :func:`subject_key` is right to separate them, but
    refusing to draw them on one axis would split the campaign's only complete absolute
    series in half over a rounding error.

    Drawing them together is sound because every checkpoint carries its own freshly
    measured control: each before-and-after pair is a within-run comparison, and the
    tree's growth is reported per checkpoint rather than averaged away.
    """
    return f"{platform_of(subject)}:{str(subject.get('tree_root_id') or '')[:12]}"


def subject_key(subject: Mapping[str, Any]) -> str:
    """Identity of the measured tree, for grouping absolute values.

    Deliberately not `tree_root_id` alone. That id is the hash of the tree's *path*, and
    this record contains one path reused for two different trees — `c95b1edd…` names both
    a 901,963-entry subject and a 60,993-entry one. Entry count separates them, and the
    engine digest separates two trees that merely happen to hold the same number.
    """
    root = str(subject.get("tree_root_id") or "")[:12]
    digest = str(subject.get("tree_engine_digest") or "")[:12]
    return f"{root}:{subject.get('tree_entries')}:{digest}"


def _metric(entry: Mapping[str, Any], name: str) -> Optional[Dict[str, Any]]:
    """One metric, with the paired and the marginal readings kept apart.

    `change_pct` and `ci95_*` are the paired estimate. `control_median` and
    `candidate_median` are the marginal medians. They are grouped under separate keys so
    a chart cannot casually plot one as an explanation of the other.
    """
    if not isinstance(entry, Mapping):
        return None
    control = entry.get("control_median")
    candidate = entry.get("candidate_median")
    low, high = entry.get("ci95_low_pct"), entry.get("ci95_high_pct")
    return {
        "metric": name,
        "absolute": {"control": control, "candidate": candidate},
        "paired": {
            "change_pct": entry.get("change_pct"),
            "ci95_low_pct": low,
            "ci95_high_pct": high,
            "pairs": entry.get("pairs"),
            "significant": bool(entry.get("significant")),
            # Read off the interval rather than a stored flag, so artifacts written
            # before the fields were split describe themselves the same way.
            "evidence": (
                "unmeasured"
                if low is None or high is None
                else "improved"
                if high < 0
                else "regressed"
                if low > 0
                else "unclear"
            ),
        },
    }


def project(experiments: Sequence[Mapping[str, Any]]) -> Dict[str, Any]:
    """Build the whole dataset from validated artifacts."""
    records: List[Dict[str, Any]] = []
    subjects: Dict[str, Dict[str, Any]] = {}

    for experiment in experiments:
        subject = experiment["subject"]
        key = subject_key(subject)
        entries = int(subject["tree_entries"])
        label = str(subject["tree_label"])
        subjects.setdefault(
            key,
            {
                "key": key,
                "labels": [],
                "platform": platform_of(subject),
                "entries": entries,
                "directories": subject.get("tree_directories"),
                "files": subject.get("tree_files"),
                "apparent_bytes": subject.get("tree_apparent_bytes"),
                "host_cpu": subject.get("host_cpu"),
                "filesystem": subject.get("filesystem"),
                "os_cache": subject.get("os_cache"),
                "synthetic": is_synthetic(subject),
                "experiments": [],
            },
        )
        if label not in subjects[key]["labels"]:
            subjects[key]["labels"].append(label)
        # One subject can be reached under several labels; synthetic is a property of
        # the tree, so any label that marks it marks the subject.
        subjects[key]["synthetic"] = subjects[key]["synthetic"] or is_synthetic(subject)
        subjects[key]["experiments"].append(experiment["id"])

        verdict = experiment["verdict"]
        decision = str(verdict["decision"])
        jobs: List[Dict[str, Any]] = []
        for result in experiment["results"]:
            metrics = {
                name: _metric(result["metrics"][name], name)
                for name in METRICS
                if name in (result.get("metrics") or {})
            }
            wall = metrics.get("wall_ns", {}).get("absolute", {}) if metrics else {}
            jobs.append(
                {
                    "job": result["job"],
                    "start_state": result.get("start_state"),
                    "invalid_samples": result.get("invalid_samples"),
                    "metrics": metrics,
                    # Normalised absolute cost, which is what makes a 60k tree and a 1M
                    # tree readable on one axis. Only wall is normalised: it is the one
                    # metric that is a straightforward per-entry cost.
                    "per_entry_ns": {
                        "control": (wall.get("control") / entries) if wall.get("control") else None,
                        "candidate": (
                            (wall.get("candidate") / entries) if wall.get("candidate") else None
                        ),
                    },
                }
            )

        control_text = str(experiment["method"].get("control") or "")
        records.append(
            {
                "id": experiment["id"],
                "number": int(str(experiment["id"]).removeprefix("exp-")),
                "date": experiment["date"],
                "title": experiment["title"],
                "hypotheses": experiment.get("hypotheses") or [],
                "decision": decision,
                "kept": kept_variant(verdict),
                # Whether the two arms are different builds. A baseline usually measures
                # one build against itself and has one value to show; an end-to-end or
                # release cell is a baseline too, and its change is the point of it.
                "compares": compares_two_builds(experiment),
                "primary_job": verdict.get("primary_job"),
                "primary_metric": verdict.get("primary_metric"),
                "change_pct": verdict.get("change_pct"),
                "reason": verdict.get("reason"),
                "commit": verdict.get("commit"),
                "control": control_text,
                "candidate": experiment["method"].get("candidate"),
                "trials": experiment["method"].get("trials"),
                "interleaved": bool(experiment["method"].get("interleaved")),
                "subject": key,
                "family": subject_family(subject),
                "platform": platform_of(subject),
                "entries": entries,
                "complexity": experiment.get("complexity") or {},
                # An experiment measuring against the pre-work binary re-measures the
                # original baseline, which is what lets its candidate be placed on one
                # absolute axis beside the others.
                "anchored": BASELINE_COMMIT in control_text,
                "jobs": jobs,
                "reference_tools": experiment.get("reference_tools") or [],
                # Experiments that shared one session share its run artifact, and with it
                # every measurement taken in it, so runs are counted by this, not by id.
                "run_artifact": experiment["method"].get("run_artifact"),
                "path": Path(str(experiment["_path"])).name,
            }
        )

    records.sort(key=lambda record: record["number"])
    dataset: Dict[str, Any] = {
        "version": DATASET_VERSION,
        "accept_threshold_pct": ACCEPT_THRESHOLD_PCT,
        "experiments": records,
        "subjects": sorted(subjects.values(), key=lambda item: -len(item["experiments"])),
    }
    dataset["anchors"] = _anchors(records)
    dataset["calibration"] = _calibration(records)
    dataset["totals"] = _totals(records)
    return dataset


def _anchors(records: Sequence[Mapping[str, Any]]) -> Dict[str, Any]:
    """The absolute series: cumulative checkpoints that share one subject and control.

    A checkpoint is an experiment whose control is the pre-work binary, so its candidate
    value and every other checkpoint's are separated only by the code between them. The
    controls are the same binary measured repeatedly, so their spread is this series'
    error bar — published beside it rather than assumed away, because on
    `cold-scan-producer` it reaches 35% and a reader comparing two checkpoints needs to
    know that before reading a 10% move as progress.
    """
    # Membership is decided by the control binary alone, never by the verdict. exp-014
    # is labelled a baseline but establishes a *mid-campaign* reference against the
    # then-current scheduler, so admitting it on its verdict put a 321 ms control into a
    # series of 627 ms ones and inflated the measured spread from 8% to 98%.
    anchored = [record for record in records if record["anchored"]]
    grouped: Dict[str, List[Mapping[str, Any]]] = {}
    for record in anchored:
        grouped.setdefault(record["family"], []).append(record)

    series: List[Dict[str, Any]] = []
    for subject, group in grouped.items():
        if len(group) < 2:
            continue
        jobs: Dict[str, Dict[str, Any]] = {}
        for record in sorted(group, key=lambda item: item["number"]):
            for job in record["jobs"]:
                wall = job["metrics"].get("wall_ns")
                if not wall:
                    continue
                slot = jobs.setdefault(job["job"], {"job": job["job"], "points": []})
                slot["points"].append(
                    {
                        "id": record["id"],
                        "number": record["number"],
                        "date": record["date"],
                        "title": record["title"],
                        # A baseline experiment has no candidate distinct from its
                        # control; its single value is the campaign's starting point.
                        "baseline": record["decision"] == "baseline",
                        "entries": record["entries"],
                        "control_ns": wall["absolute"]["control"],
                        "candidate_ns": wall["absolute"]["candidate"],
                        "per_entry_ns": job["per_entry_ns"]["candidate"],
                    }
                )
        for slot in jobs.values():
            controls = [point["control_ns"] for point in slot["points"] if point["control_ns"]]
            slot["baseline_ns"] = min(controls) if controls else None
            slot["baseline_low_ns"] = min(controls) if controls else None
            slot["baseline_high_ns"] = max(controls) if controls else None
            slot["baseline_spread_pct"] = (
                (max(controls) / min(controls) - 1) * 100 if len(controls) > 1 else None
            )
        ordered = sorted(group, key=lambda item: item["number"])
        series.append(
            {
                "family": subject,
                "platform": group[0]["platform"],
                "entries_first": ordered[0]["entries"],
                "entries_last": ordered[-1]["entries"],
                "subjects": sorted({record["subject"] for record in group}),
                "checkpoints": [record["id"] for record in sorted(group, key=lambda r: r["number"])],
                "jobs": sorted(jobs.values(), key=lambda item: item["job"]),
            }
        )
    series.sort(key=lambda item: -len(item["checkpoints"]))
    return {"series": series}


def _calibration(records: Sequence[Mapping[str, Any]]) -> List[Dict[str, Any]]:
    """Third-party timings on the same trees, for scale only.

    These never enter an accept decision — the tools answer a different question with
    different guarantees. They are worth publishing because they say what the numbers
    mean: on the 60k subject `dust` itself ranges from 210 ms to 327 ms across runs of
    the same unchanged binary, which is the clearest available statement of why a
    single-run before-and-after comparison would have been worthless.

    A row is one experiment's reading, and `run` names the session it came from, so two
    experiments measured in one session count as one run, not two.
    """
    rows: List[Dict[str, Any]] = []
    for record in records:
        for tool in record["reference_tools"]:
            rows.append(
                {
                    "id": record["id"],
                    "run": record.get("run_artifact"),
                    "subject": record["subject"],
                    "platform": record["platform"],
                    "entries": record["entries"],
                    "tool": tool.get("name"),
                    "wall_ns": tool.get("wall_ns_median"),
                    "per_entry_ns": (
                        tool["wall_ns_median"] / record["entries"]
                        if tool.get("wall_ns_median")
                        else None
                    ),
                }
            )
    return rows


def _totals(records: Sequence[Mapping[str, Any]]) -> Dict[str, Any]:
    """Counts a reader would otherwise tally by hand, and could tally differently."""
    decisions: Dict[str, int] = {}
    platforms: Dict[str, int] = {}
    lines = 0
    for record in records:
        decisions[record["decision"]] = decisions.get(record["decision"], 0) + 1
        platforms[record["platform"]] = platforms.get(record["platform"], 0) + 1
        if record["decision"] == "accepted":
            lines += int(record["complexity"].get("lines_changed") or 0)
    dates = sorted(record["date"] for record in records)
    return {
        "experiments": len(records),
        "decisions": decisions,
        "platforms": platforms,
        "accepted_lines_changed": lines,
        "first_date": dates[0] if dates else None,
        "last_date": dates[-1] if dates else None,
        "hypotheses": len(
            {
                re.match(r"(H\d+|S\d+)", str(hypothesis)).group(1)
                for record in records
                for hypothesis in record["hypotheses"]
                if re.match(r"(H\d+|S\d+)", str(hypothesis))
            }
        ),
    }


def load_history(directory: Path) -> List[Dict[str, Any]]:
    """Project each history cell's summary to what the page draws.

    A history cell times every milestone build in one interleaved session on one tree, so
    its milestones compare with each other directly, which no chain of experiments can.
    Cells are listed by their `display_order`, then by file name.
    """
    cells = []
    summaries = []
    for path in sorted(directory.glob("*.json")) if directory.is_dir() else []:
        summaries.append((path, json.loads(path.read_text(encoding="utf-8"))))
    summaries.sort(key=lambda item: (item[1].get("display_order", float("inf")), item[0].name))
    for path, summary in summaries:
        subject = summary.get("subject") or {}
        host = summary.get("host") or {}
        regime = summary.get("regime") or {}
        # The paired figure is keyed by the build the cell is anchored on; a cell that
        # names no anchor has no paired figures to read.
        reference = summary.get("reference_build")
        paired_key = reference_key(reference) if reference else None
        milestones = []
        for item in summary.get("milestones") or []:
            paired = (item.get(paired_key) if paired_key else None) or {}
            milestones.append(
                {
                    "label": item["label"],
                    "role": item.get("role") or "",
                    "short": item.get("short") or item["label"],
                    "includes": item.get("includes") or "",
                    "after_experiment": item.get("after_experiment") or "",
                    "commit": (item.get("commit") or "")[:8],
                    "date": (item.get("commit_date") or "")[:10],
                    "version": item.get("version") or "",
                    "wall_ms": (item.get("wall_ms") or {}).get("median"),
                    "peak_rss_mib": (item.get("peak_rss_mib") or {}).get("median"),
                    "user_s": (item.get("cpu_s_median") or {}).get("user"),
                    "system_s": (item.get("cpu_s_median") or {}).get("system"),
                    "vs_latest_pct": paired.get("median_change_pct"),
                    "vs_latest_ci95_pct": paired.get("ci95_change_pct"),
                    "supported": item.get("supported", True),
                }
            )
        headline = summary.get("headline") or {}
        cells.append(
            {
                "id": path.stem,
                "component": summary.get("component"),
                "job": summary.get("job") or summary.get("component"),
                "component_digest": summary.get("component_digest"),
                "manifest_version": summary.get("manifest_version"),
                "platform": summary.get("platform") or host.get("system") or "",
                "reference_build": reference,
                "subject": subject.get("label") or path.stem,
                "title": subject.get("title") or subject.get("label") or path.stem,
                "entries": (subject.get("counts") or {}).get("total"),
                "storage": subject.get("storage") or "",
                "cpu": host.get("cpu_model") or "",
                "regime": regime.get("host_regime") or "",
                "stage": regime.get("campaign_stage") or "",
                "above_quiet_gate": (regime.get("cpu_busy_pct_at_sample_boundaries") or {}).get(
                    "share_above_quiet_gate"
                ),
                "trials": (summary.get("rounds") or {}).get("trials"),
                "invalid_samples": summary.get("invalid_samples"),
                "speedup_x": headline.get("paired_speedup_x"),
                "speedup_x_ci95": headline.get("paired_speedup_x_ci95"),
                "milestones": milestones,
            }
        )
    return cells


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser(prog="benchmarks.realtree.timeline", description=__doc__)
    parser.add_argument("--experiments", type=Path, default=EXPERIMENTS_DIR)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--history", type=Path, default=HISTORY_DIR)
    parser.add_argument("--suite", type=Path, default=SUITE_PATH)
    parser.add_argument(
        "--prepared",
        default="",
        help="date this projection was assembled; the only date the report prints",
    )
    parser.add_argument(
        "--check",
        action="store_true",
        help="fail if the committed projection is not what the artifacts produce",
    )
    arguments = parser.parse_args(list(argv))

    try:
        experiments = summary.load_experiments(arguments.experiments)
    except SummaryError as error:
        print(f"error: {error}", file=sys.stderr)
        return 1
    if not experiments:
        print("no experiment artifacts found", file=sys.stderr)
        return 1
    dataset = project(experiments)
    # A committed cell must still say what its own stored run says: its figures are
    # derived again from the run artifact, and the projection refuses a cell that drifted
    # (a hand edit, or a summarizer change that was not re-run).
    drift = check_cells(arguments.history)
    if drift:
        for problem in drift:
            print(f"error: history cell drift: {problem}", file=sys.stderr)
        return 1
    dataset["history"] = load_history(arguments.history)
    # Every job the loop has measured must count toward the score, or a kept change
    # could improve something the score cannot see. Refuse to project until it does.
    suite = load_suite(arguments.suite)
    missing = unmapped_jobs(dataset["experiments"], suite)
    if missing:
        print(
            f"error: {arguments.suite} maps no index component for job(s) "
            f"{', '.join(missing)}; add each to job_components with a component",
            file=sys.stderr,
        )
        return 1
    dataset["index"] = project_index(dataset["history"], suite)
    dataset["index_jobs"] = dict(sorted(suite["job_components"].items()))
    dataset["shipped_version"] = _shipped_version(CORE_CARGO_TOML)
    dataset["standing_evidence"] = load_standing_evidence(STANDING_EVIDENCE_PATH)
    # Carried in the dataset rather than stamped at render time, so the drift check
    # compares evidence against evidence and does not fail every midnight.
    preserved = _preserved_prepared(arguments.out)
    last_date = str((dataset.get("totals") or {}).get("last_date") or "")
    dataset["prepared"] = arguments.prepared or max(preserved, last_date)
    rendered = json.dumps(dataset, indent=1, sort_keys=True)
    # A committed generated file is a claim about the artifacts, and nothing stops a
    # person editing an experiment and forgetting to regenerate. Then the page keeps
    # asserting the old numbers with the record's authority behind it, which is worse
    # than having no page. The gate re-derives and compares.
    if arguments.check:
        return _check(arguments.out, rendered)
    arguments.out.parent.mkdir(parents=True, exist_ok=True)
    write_text_atomic(arguments.out, rendered, encoding="utf-8")
    print(
        f"wrote {arguments.out} from {len(experiments)} experiments "
        f"across {len(dataset['subjects'])} subjects",
        file=sys.stderr,
    )
    return 0


def _shipped_version(cargo_toml: Path) -> str:
    """Read the shipped `fdu-core` crate version from Cargo.toml via tomllib."""
    import tomllib

    if not cargo_toml.is_file():
        raise FileNotFoundError(f"missing {cargo_toml}")
    parsed = tomllib.loads(cargo_toml.read_text(encoding="utf-8"))
    version = (parsed.get("package") or {}).get("version")
    if isinstance(version, str) and version.strip():
        return version.strip()
    if isinstance(version, Mapping) and version.get("workspace") is True:
        workspace_toml = cargo_toml.parent.parent.parent / "Cargo.toml"
        if workspace_toml.is_file():
            ws = tomllib.loads(workspace_toml.read_text(encoding="utf-8"))
            ws_ver = ((ws.get("workspace") or {}).get("package") or {}).get("version")
            if isinstance(ws_ver, str) and ws_ver.strip():
                return ws_ver.strip()
    raise ValueError(f"{cargo_toml}: could not determine package.version")


def _load_json_maybe_gz(path: Path) -> Dict[str, Any]:
    if path.suffix == ".gz":
        with gzip.open(path, "rt", encoding="utf-8") as handle:
            return json.load(handle)
    return json.loads(path.read_text(encoding="utf-8"))


def load_standing_evidence(manifest_path: Path) -> Dict[str, Any]:
    """Project registered floor scoreboards and peer tool comparisons into the dataset.

    Fails closed if the manifest or any registered artifact/report path is missing so a
    renamed file or wrong working directory cannot silently blank progress-report tables.
    """
    if not manifest_path.is_file():
        raise FileNotFoundError(f"missing standing-evidence manifest: {manifest_path}")
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    floors: List[Dict[str, Any]] = []
    for entry in manifest.get("floor_scoreboards") or []:
        artifact_path = Path(entry["path"])
        if not artifact_path.is_file():
            raise FileNotFoundError(
                f"{manifest_path}: missing floor_scoreboard artifact {artifact_path}"
            )
        report_path = entry.get("report")
        if report_path and not Path(report_path).is_file():
            raise FileNotFoundError(
                f"{manifest_path}: missing floor_scoreboard report {report_path}"
            )
        raw = _load_json_maybe_gz(artifact_path)
        subjects_out: List[Dict[str, Any]] = []
        for subj in raw.get("subjects") or []:
            scored = subj.get("scored") or {}
            rows_by_name = {
                row["instrument"]: row for row in (scored.get("rows") or []) if "instrument" in row
            }
            floor_row = rows_by_name.get("parfloor-stat") or {}
            tiers: Dict[str, Any] = {}
            for tier_name in ("aggregate", "tree", "index"):
                row = rows_by_name.get(tier_name)
                if not row:
                    continue
                rss_bytes = row.get("max_rss_bytes")
                tiers[tier_name] = {
                    "wall_ms": row.get("median_ms"),
                    "x_floor": row.get("x_floor"),
                    "peak_rss_mib": round(rss_bytes / (1024 * 1024), 1)
                    if isinstance(rss_bytes, (int, float))
                    else None,
                }
            subjects_out.append(
                {
                    "label": subj.get("label") or scored.get("label") or "unknown",
                    "entries": subj.get("entries") or scored.get("entries") or 0,
                    "parfloor_stat_ms": floor_row.get("median_ms"),
                    "tiers": tiers,
                }
            )
        floors.append(
            {
                "id": entry.get("id"),
                "platform": entry.get("platform"),
                "version": entry.get("version"),
                "commit": raw.get("commit"),
                "host_regime": raw.get("host_regime"),
                "trials": raw.get("trials"),
                "report": entry.get("report"),
                "subjects": subjects_out,
            }
        )

    peers: List[Dict[str, Any]] = []
    for entry in manifest.get("peer_comparisons") or []:
        artifact_path = Path(entry["path"])
        if not artifact_path.is_file():
            raise FileNotFoundError(
                f"{manifest_path}: missing peer_comparison artifact {artifact_path}"
            )
        report_path = entry.get("report")
        if report_path and not Path(report_path).is_file():
            raise FileNotFoundError(
                f"{manifest_path}: missing peer_comparison report {report_path}"
            )
        raw = _load_json_maybe_gz(artifact_path)
        anchor = str(raw.get("anchor") or "fdu")
        rows_out: List[Dict[str, Any]] = []
        for tool_name, stats in sorted((raw.get("statistics") or {}).items()):
            if tool_name.startswith("fdu-"):
                continue
            comp_vs = (stats.get("competitor_vs_fdu") or {}).get("wall_ns") or {}
            tools_map = stats.get("tools") or {}
            fdu_wall = ((tools_map.get(anchor) or {}).get("metrics") or {}).get("wall_ns") or {}
            tool_wall = ((tools_map.get(tool_name) or {}).get("metrics") or {}).get("wall_ns") or {}
            fdu_med = fdu_wall.get("median")
            tool_med = tool_wall.get("median")
            rows_out.append(
                {
                    "tool": tool_name,
                    "fdu_ms": (fdu_med / 1e6) if isinstance(fdu_med, (int, float)) else None,
                    "tool_ms": (tool_med / 1e6) if isinstance(tool_med, (int, float)) else None,
                    "change_pct": comp_vs.get("median_change_pct"),
                    "ci95_change_pct": comp_vs.get("ci95_change_pct"),
                    "pairs": comp_vs.get("pairs"),
                }
            )
        conditions = raw.get("conditions") or {}
        peers.append(
            {
                "id": entry.get("id"),
                "platform": entry.get("platform"),
                "workload": entry.get("workload"),
                "version": entry.get("version"),
                "tree_label": (raw.get("tree") or {}).get("label"),
                "host_regime": conditions.get("host_regime"),
                "trials": conditions.get("trials"),
                "report": entry.get("report"),
                "rows": rows_out,
            }
        )
    return {"floor_scoreboards": floors, "peer_comparisons": peers}


def _preserved_prepared(out: Path) -> str:
    """Keep the existing preparation date unless one is given.

    Regenerating because an artifact changed should change the numbers, not the date; and
    a date read from the clock would make the drift check fail every midnight for reasons
    that have nothing to do with the record.
    """
    if not out.exists():
        return ""
    try:
        return str(json.loads(out.read_text(encoding="utf-8")).get("prepared") or "")
    except (json.JSONDecodeError, OSError):
        return ""


def _check(path: Path, expected: str) -> int:
    """Compare a committed generated file with what the sources produce now."""
    if not path.exists():
        print(f"{path} is missing; run `make perf-report`", file=sys.stderr)
        return 1
    if path.read_text(encoding="utf-8") != expected:
        print(
            f"{path} is stale: the artifacts no longer produce it. Run `make perf-report` "
            "and commit the result.",
            file=sys.stderr,
        )
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
