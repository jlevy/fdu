"""Write a measurement run out as a soft-schema experiment artifact.

    python -m benchmarks.realtree record \\
      --run explorations/benchmarks/results/realtree/run-exp002-....json \\
      --id exp-002 --title "Parallel revalidation sweep" \\
      --hypothesis H9 --decision rejected \\
      --control "exp001 parallel scan" --candidate "parallel revalidation too" \\
      --reason "-2.59% is real but under the 3% bar for 180 lines of concurrency" \\
      --lines-changed 180

The measured half of the artifact is read from the run, never retyped. The judged
half — hypothesis, complexity, decision, reasoning — comes from the operator, because
those are the parts a measurement cannot supply.
"""

from __future__ import annotations

import argparse
import json
import subprocess
import sys
from pathlib import Path
from typing import Any, Dict, List, Mapping, Sequence

from pydantic import ValidationError

from benchmarks.atomic_write import write_text_atomic
from benchmarks.realtree import experiment as experiment_model
from benchmarks.realtree import ledger, native_frontends
from benchmarks.realtree.summary import SummaryError, _validator, model_error

EXPERIMENTS_DIR = Path("docs/project/experiments")
SCHEMA_NAME = "experiment.schema.yaml"


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser(prog="benchmarks.realtree record", description=__doc__)
    parser.add_argument(
        "--run",
        required=True,
        type=Path,
        help="the run document, plain (.json) or gzipped (.json.gz); recorded as run_artifact",
    )
    parser.add_argument("--id", required=True, help="exp-NNN")
    parser.add_argument("--title", required=True)
    parser.add_argument("--hypothesis", action="append", default=[], dest="hypotheses")
    parser.add_argument("--control", required=True)
    parser.add_argument("--candidate", required=True)
    parser.add_argument(
        "--decision",
        required=True,
        choices=(
            "accepted", "rejected", "superseded", "blocked", "in-progress", "baseline"
        ),
        help=(
            "'accepted' is refused when the primary job holds any invalid timed sample: "
            "that cell is inconclusive and is rerun whole"
        ),
    )
    parser.add_argument("--primary-job", required=True)
    parser.add_argument("--primary-metric", default="wall_ns")
    parser.add_argument("--reason", required=True)
    parser.add_argument("--commit", default=None)
    parser.add_argument(
        "--kept",
        choices=("candidate", "control", "neither"),
        default=None,
        help=(
            "which measured arm is in the product after this verdict, when it is not "
            "what the decision implies: 'control' for an accepted arm that never shipped, "
            "'candidate' for a rejected change that shipped anyway, 'neither' for an "
            "evidence stage that decided a claim about code that ships regardless. The "
            "artifact always states it; omitted, it is written as the decision implies"
        ),
    )
    parser.add_argument("--lines-changed", type=int, default=0)
    parser.add_argument("--new-dependency", action="append", default=[])
    parser.add_argument("--new-unsafe", type=int, default=0)
    parser.add_argument("--failure-mode", action="append", default=[])
    parser.add_argument("--complexity-note", default="")
    parser.add_argument(
        "--tree-provenance",
        help=(
            "How this run's tree was obtained, precisely enough to obtain it again: "
            "the generator command with its arguments and the generator's revision, the "
            "clone source and revision, or the reason no recipe exists. The run cannot "
            "infer this, and there is no default: an unrecorded provenance renders as a "
            "tree nobody else can obtain, which is a claim, not an absence."
        ),
    )
    parser.add_argument(
        "--tree-reconstructible",
        action="store_true",
        help=(
            "Following --tree-provenance yields a tree of the same shape: the same "
            "counts, sizes, depth and layout, which is what a timing comparison rests "
            "on. Not the same engine digest -- that binds inode, device and "
            "timestamps, so no regenerated tree ever reproduces one. Omit for a live "
            "workspace or an unpinned clone."
        ),
    )
    parser.add_argument("--corpus-provenance", help="How the native source inventory can be obtained again")
    parser.add_argument("--corpus-reconstructible", action="store_true")
    parser.add_argument("--original-qualification", type=Path)
    parser.add_argument("--entity-qualification", type=Path)
    parser.add_argument("--build-receipt", type=Path)
    parser.add_argument("--control-variant", default=None)
    parser.add_argument("--candidate-variant", default=None)
    parser.add_argument("--body", type=Path, help="Markdown body file; a stub is written otherwise")
    parser.add_argument("--output-dir", type=Path, default=EXPERIMENTS_DIR)
    parser.add_argument("--no-validate", action="store_true")
    arguments = parser.parse_args(list(argv))

    if not ((arguments.tree_provenance or "").strip() or (arguments.corpus_provenance or "").strip()):
        parser.error("provide --tree-provenance for engine evidence or --corpus-provenance for native evidence")
    try:
        run = ledger.load(arguments.run)
    except (OSError, ValueError) as error:
        parser.error(str(error))
    if not isinstance(run, dict):
        parser.error("the measurement artifact must contain a JSON object")
    if run.get("schema") == native_frontends.SCHEMA:
        try:
            return _record_native(arguments, run)
        except (OSError, ValueError) as error:
            parser.error(str(error))

    if any((
        arguments.corpus_provenance, arguments.corpus_reconstructible,
        arguments.original_qualification, arguments.entity_qualification, arguments.build_receipt,
    )):
        parser.error("native evidence arguments require a native frontend process run")
    if not arguments.tree_provenance or not arguments.tree_provenance.strip():
        parser.error(
            "--tree-provenance may not be empty: name the generator command and its "
            "revision, the clone source and revision, or the reason no recipe exists"
        )

    try:
        headline = _headline(run, arguments)
        _refuse_an_accept_from_an_inconclusive_cell(run, arguments)
    except ValueError as error:
        parser.error(str(error))
    payload = experiment_model.from_run(
        run,
        experiment_id=arguments.id,
        title=arguments.title,
        hypotheses=arguments.hypotheses,
        control=arguments.control,
        candidate=arguments.candidate,
        run_artifact=str(arguments.run),
        control_variant=arguments.control_variant,
        candidate_variant=arguments.candidate_variant,
        complexity=_complexity(arguments),
        verdict={
            "decision": arguments.decision,
            "primary_job": arguments.primary_job,
            "primary_metric": arguments.primary_metric,
            "change_pct": headline,
            "reason": arguments.reason,
            "commit": arguments.commit,
            # Written out even when it is what the decision implies, so the claim that
            # an arm shipped sits in the diff under the decision rather than being
            # inferred by whoever draws the page.
            "kept": arguments.kept or experiment_model.kept_arm({"decision": arguments.decision}),
        },
        tree_provenance=arguments.tree_provenance,
        tree_reconstructible=arguments.tree_reconstructible,
    )
    # The model is the contract, and it checks more than shape: the headline has to be
    # the figure the results hold, and the kept arm has to be one the verdict can name.
    # Refused before anything is written, so a bad artifact never exists to be
    # regenerated from.
    try:
        experiment_model.Experiment.model_validate(payload)
    except ValidationError as error:
        parser.error(model_error(error))

    return _write_record(arguments, payload)


def _complexity(arguments: argparse.Namespace) -> dict[str, Any]:
    return {
        "lines_changed": arguments.lines_changed,
        "new_dependencies": arguments.new_dependency,
        "new_unsafe_blocks": arguments.new_unsafe,
        "new_failure_modes": arguments.failure_mode,
        "notes": arguments.complexity_note,
    }


def _record_native(arguments: argparse.Namespace, run: Mapping[str, Any]) -> int:
    from benchmarks.realtree import native_experiment

    if arguments.primary_job != native_frontends.JOB:
        raise ValueError(f"native evidence uses --primary-job {native_frontends.JOB}")
    if arguments.tree_provenance or arguments.tree_reconstructible:
        raise ValueError("native evidence uses --corpus-provenance and --corpus-reconstructible")
    if not arguments.corpus_provenance or not arguments.corpus_provenance.strip():
        raise ValueError("--corpus-provenance must name how to obtain the original source inventory")
    if not arguments.original_qualification or not arguments.entity_qualification:
        raise ValueError("native evidence requires both --original-qualification and --entity-qualification")
    if arguments.kept not in (None, "neither") or arguments.control_variant or arguments.candidate_variant:
        raise ValueError("native evidence has a fixed pair and no retained product arm")

    paths = {
        "run": arguments.run,
        "original_qualification": arguments.original_qualification,
        "entity_qualification": arguments.entity_qualification,
    }
    if arguments.build_receipt is not None:
        paths["build_receipt"] = arguments.build_receipt
    evidence = {role: _archived_evidence(path) for role, path in paths.items()}
    payload = replay_native_experiment(
        run,
        evidence=evidence,
        experiment_id=arguments.id,
        title=arguments.title,
        hypotheses=arguments.hypotheses,
        control=arguments.control,
        candidate=arguments.candidate,
        decision=arguments.decision,
        reason=arguments.reason,
        corpus_provenance=arguments.corpus_provenance,
        corpus_reconstructible=arguments.corpus_reconstructible,
        primary_metric=arguments.primary_metric,
        complexity=_complexity(arguments),
        commit=arguments.commit,
    )
    return _write_record(arguments, payload, contract=native_experiment.CONTRACT,
                         schema_name=native_experiment.SCHEMA_NAME)


def _archived_evidence(path: Path) -> tuple[str, bytes]:
    # The manifest survives a checkout in a different place. Store evidence through
    # the same repo-relative archive paths that the reader later replays.
    resolved = path.resolve(strict=True)
    try:
        relative = resolved.relative_to(Path.cwd())
    except ValueError as error:
        raise ValueError("store native experiment evidence inside the repository before recording") from error
    return relative.as_posix(), resolved.read_bytes()


def replay_native_experiment(
    run: Mapping[str, Any],
    *,
    evidence: Mapping[str, tuple[str, bytes]],
    **assessment: Any,
) -> dict[str, Any]:
    """Recompute the component statistics before constructing a persisted record."""
    from benchmarks.realtree import native_experiment, native_replay

    build = evidence.get("build_receipt")
    result = native_replay.replay(
        run,
        original_qualification_raw=native_experiment.evidence_payload(*evidence["original_qualification"]),
        entity_qualification_raw=native_experiment.evidence_payload(*evidence["entity_qualification"]),
        build_receipt_raw=native_experiment.evidence_payload(*build) if build is not None else None,
    )
    return native_experiment.from_run(run, replay=result, evidence=evidence, **assessment)


def _write_record(
    arguments: argparse.Namespace,
    payload: Mapping[str, Any],
    *,
    contract: str = experiment_model.CONTRACT,
    schema_name: str = SCHEMA_NAME,
) -> int:
    body = arguments.body.read_text(encoding="utf-8") if arguments.body else _stub_body(payload)
    destination = arguments.output_dir / f"{arguments.id}-{_slug(arguments.title)}.md"
    destination.parent.mkdir(parents=True, exist_ok=True)
    write_text_atomic(destination, _render(payload, body, contract=contract, schema_name=schema_name),
                      encoding="utf-8")
    print(f"wrote {destination}", file=sys.stderr)
    return 0 if arguments.no_validate else _validate(destination, contract=contract)


def _headline(run: Mapping[str, Any], arguments: argparse.Namespace) -> Any:
    """The change for *this* experiment's control and candidate.

    A sweep run holds a comparison per variant, so taking whichever one came first
    would report the wrong pair — the two-thread result for a four-thread experiment,
    say. The recorded variant names are the ones that decide.
    """
    comparison = _selected_comparison(run, arguments)
    if comparison is None:
        return None
    metrics = comparison["metrics"]
    if arguments.primary_metric not in metrics:
        available = ", ".join(sorted(metrics)) or "none"
        raise ValueError(
            f"comparison has no metric named {arguments.primary_metric!r}; it has {available}"
        )
    entry = metrics[arguments.primary_metric]
    # The harness keeps the metric key with a null value when no valid pairs remain.
    # Recording that absence must not invent a measured change or hide a misspelling.
    if entry is None:
        return None
    return entry["median_change_pct"]


def _refuse_an_accept_from_an_inconclusive_cell(
    run: Mapping[str, Any], arguments: argparse.Namespace
) -> None:
    """Refuse ``accepted`` when the primary job holds any invalid timed sample.

    The accept rule requires that no sample was invalidated, and the loop reruns such a
    cell whole rather than reading a verdict off the valid pairs that remain. The
    harness exits 3 and prints INCONCLUSIVE for it, and this is the same rule at the
    point where it would otherwise become permanent. Every variant of the job counts,
    as it does for the printed verdict, because the arms share one interleaved cell.

    Only ``accepted`` claims the accept arithmetic passed. The other decisions are
    judgments it does not make -- a rejection, a supersession, a block, a provisional
    retention, a baseline -- and stay recordable; the record carries the pair's invalid
    count, and the ledger says those jobs prove nothing.
    """
    if arguments.decision != "accepted":
        return
    statistics = run["statistics"].get(arguments.primary_job)
    if statistics is None:
        # `_headline` has already refused a job the run does not hold.
        return
    total = ledger.job_invalid_samples(statistics)
    if not total:
        return
    counts = ", ".join(
        f"{name} {entry['invalid']}"
        for name, entry in sorted((statistics.get("variants") or {}).items())
        if (entry or {}).get("invalid")
    )
    plural = "" if total == 1 else "s"
    raise ValueError(
        f"--decision accepted refused: job {arguments.primary_job!r} has {total} invalid "
        f"timed sample{plural} ({counts}), so the cell is inconclusive. The accept rule "
        "requires that no sample was invalidated: rerun the cell whole rather than "
        "recording an accept from the valid pairs that remain"
    )


def _selected_comparison(run: Mapping[str, Any], arguments: argparse.Namespace) -> Any:
    """Exactly the comparison the recording arguments name, or an error.

    Every ambiguous case is refused rather than resolved, because each one silently
    records a number that belongs to a different pair of variants — and an experiment
    artifact is the permanent record the ledger is regenerated from.
    """
    if bool(arguments.control_variant) != bool(arguments.candidate_variant):
        raise ValueError("--control-variant and --candidate-variant must be given together")

    statistics_by_job = run["statistics"]
    statistics = statistics_by_job.get(arguments.primary_job)
    if statistics is None:
        available = ", ".join(sorted(statistics_by_job)) or "none"
        raise ValueError(f"run has no job named {arguments.primary_job!r}; it has {available}")
    comparisons = statistics["comparisons"]

    if arguments.control_variant and arguments.candidate_variant:
        key = f"{arguments.candidate_variant}_vs_{arguments.control_variant}"
        comparison = comparisons.get(key)
        if comparison is None:
            available = ", ".join(sorted(comparisons)) or "none"
            raise ValueError(f"run has no comparison named {key!r}; it has {available}")
        return comparison

    if len(comparisons) > 1:
        raise ValueError(
            "a run with several comparisons needs --control-variant and "
            "--candidate-variant to say which pair this experiment is about"
        )
    if not comparisons:
        return None
    return next(iter(comparisons.values()))


def _render(
    payload: Mapping[str, Any],
    body: str,
    *,
    contract: str = experiment_model.CONTRACT,
    schema_name: str = SCHEMA_NAME,
) -> str:
    """Emit frontmatter plus body.

    YAML is written by hand rather than through a dumper so the key order matches the
    order a reader wants: what it is, what it ran on, what happened, what we decided.
    An alphabetising dumper would bury the verdict between `method` and `results`.
    """
    lines: List[str] = ["---"]
    lines.append(f"title: {_scalar(payload['title'])}")
    lines.append("softschema:")
    lines.append(f"  contract: {contract}")
    lines.append(f"  schema: {schema_name}")
    lines.append("  envelope: experiment")
    lines.append("  status: enforced")
    lines.append("experiment:")
    lines.extend(_yaml(payload, indent=2))
    lines.append("---")
    lines.append("")
    return "\n".join(lines) + body.rstrip() + "\n"


def _yaml(value: Any, *, indent: int) -> List[str]:
    pad = " " * indent
    lines: List[str] = []
    if isinstance(value, dict):
        for key, item in value.items():
            if isinstance(item, dict):
                if not item:
                    lines.append(f"{pad}{key}: {{}}")
                    continue
                lines.append(f"{pad}{key}:")
                lines.extend(_yaml(item, indent=indent + 2))
            elif isinstance(item, list):
                if not item:
                    lines.append(f"{pad}{key}: []")
                    continue
                lines.append(f"{pad}{key}:")
                for element in item:
                    if isinstance(element, dict):
                        rendered = _yaml(element, indent=indent + 4)
                        lines.append(f"{pad}  - {rendered[0].strip()}")
                        lines.extend(rendered[1:])
                    else:
                        lines.append(f"{pad}  - {_scalar(element)}")
            else:
                lines.append(f"{pad}{key}: {_scalar(item)}")
    return lines


def _scalar(value: Any) -> str:
    if value is None:
        return "null"
    if isinstance(value, bool):
        return "true" if value else "false"
    if isinstance(value, (int, float)):
        return repr(value)
    text = str(value)
    if _needs_quoting(text):
        return json.dumps(text, ensure_ascii=False)
    return text


#: Characters that make a plain scalar ambiguous, and would change how YAML parses it.
_YAML_SPECIAL = set(":#{}[]&*!|>'\"%@`,")

#: Plain scalars YAML reads as something other than a string.
_YAML_KEYWORDS = {
    "true", "false", "yes", "no", "on", "off", "null", "none", "~", "y", "n",
}


def _is_iso_date(text: str) -> bool:
    """Whether YAML would read this plain scalar as a date rather than a string."""
    return (
        len(text) == 10
        and text[4] == "-"
        and text[7] == "-"
        and text[:4].isdigit()
        and text[5:7].isdigit()
        and text[8:].isdigit()
    )


def _needs_quoting(text: str) -> bool:
    """Whether a string has to be quoted to survive a YAML round trip as a string.

    A string such as ``"1"`` written plainly comes back as the integer 1, which then
    fails the schema for the right reason but the wrong cause. Quoting is decided by
    what YAML would do with the text, not by whether it looks tidy.
    """
    if text == "" or text.strip() != text or any(ord(character) < 32 for character in text):
        return True
    if text.lower() in _YAML_KEYWORDS:
        return True
    if _is_iso_date(text):
        # YAML resolves a plain ISO date to a date object, not a string, so an
        # unquoted `date: 2026-08-13` fails the contract's `date: str` on the way back
        # in. Every artifact written before this was quoted had that defect, invisible
        # because `_validate` skips when the softschema CLI is unavailable.
        return True
    if any(character in _YAML_SPECIAL for character in text):
        return True
    if text[0] in "-?%":
        return True
    try:
        float(text)
    except ValueError:
        pass
    else:
        # Parses as a number, so it would not come back as a string.
        return True
    return False


def _slug(title: str) -> str:
    kept = [character.lower() if character.isalnum() else "-" for character in title]
    slug = "".join(kept)
    while "--" in slug:
        slug = slug.replace("--", "-")
    return slug.strip("-")[:60]


def _stub_body(payload: Mapping[str, Any]) -> str:
    verdict = payload["verdict"]
    return f"""# {payload["title"]}

## Hypothesis

{", ".join(payload["hypotheses"]) or "—"}: _state what you expected to be slow, why,
and which metric would move._

## What was tried

_The smallest change that tests the hypothesis._

## What the numbers said

_Read the tables in the frontmatter. Say what surprised you._

## Verdict

**{verdict["decision"].upper()}** — {verdict["reason"]}
"""


def _validate(path: Path, *, contract: str = experiment_model.CONTRACT) -> int:
    """Validate through the softschema CLI, if it is reachable."""
    try:
        completed = subprocess.run(
            [*_validator(), "validate", str(path)],
            capture_output=True,
            timeout=300,
        )
    except (SummaryError, FileNotFoundError, subprocess.TimeoutExpired) as error:
        # SummaryError is what `_validator` raises when it cannot find softschema at
        # all. It belongs here rather than propagating: the validator lives in the dev
        # group, `record` is normally invoked without it, and recording an experiment
        # must not fail because the optional post-write check is unavailable.
        print(f"skipped validation: {error}", file=sys.stderr)
        return 0
    stdout = completed.stdout.decode("utf-8", errors="replace")
    stderr = completed.stderr.decode("utf-8", errors="replace")
    if completed.returncode != 0:
        print(stdout or stderr, file=sys.stderr)
        return completed.returncode
    print("validated against " + contract, file=sys.stderr)
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
