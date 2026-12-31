"""Read `fdu.report/15` (and `/14`) JSON for the correctness runbook scripts.

Both comparison scripts compare an answer with a cold oracle and check separately how the
answer was produced. The answer is the report without the root fields that describe a
single delivery: `provenance` (source, freshness, and timings) and the instant ages are
measured from, `age_reference_ns` and its RFC 3339 rendering `age_reference_at`. Ages
move with that instant, so instead of comparing them across runs, each report's ages,
list rows and tree nodes alike, are checked against its own reference instant.
"""

from __future__ import annotations

import json

# Root fields that legitimately differ between two runs of one request.
DELIVERY_FIELDS = frozenset({"provenance", "age_reference_ns", "age_reference_at"})
# Fields at any depth that are read at each run rather than from the tree: a row's age,
# an age band's edges as instants, which follow the reference instant, and a volume's
# available space and when it was observed, which the host decides. A band's tallies and
# a volume's capacity and counted bytes are the tree's, so they are compared.
PER_READ_FIELDS = frozenset(
    {
        "age_ns",
        "since_ns",
        "before_ns",
        "since_at",
        "before_at",
        "available_bytes",
        "observed_at",
        "observed_at_ns",
    }
)


def parse(out: str) -> dict | None:
    try:
        doc = json.loads(out)
    except json.JSONDecodeError:
        return None
    return doc if isinstance(doc, dict) else None


def answer(out: str) -> object:
    """The report without its delivery and per-read fields, or the raw text if not JSON."""
    doc = parse(out)
    if doc is None:
        return out

    def strip_per_read(node: object) -> object:
        if isinstance(node, dict):
            return {k: strip_per_read(v) for k, v in node.items() if k not in PER_READ_FIELDS}
        if isinstance(node, list):
            return [strip_per_read(item) for item in node]
        return node

    return strip_per_read({k: v for k, v in doc.items() if k not in DELIVERY_FIELDS})


def age_problems(out: str) -> list[str]:
    """Rows whose `age_ns` is not their reference instant minus their `time_ns`.

    Every object carrying an `age_ns` is checked, a flat row or a tree node at any depth.
    An age is unknown (null) when the report has no reference instant, when the row's
    subtree was not listed in full (`complete: false`), or when the row has no time, as
    a tree node that counts no entry has none.
    """
    doc = parse(out)
    if doc is None:
        return []
    reference = doc.get("age_reference_ns")
    problems: list[str] = []

    def visit(node: object) -> None:
        if isinstance(node, dict):
            if "age_ns" in node:
                time = node.get("time_ns")
                known = reference is not None and time is not None
                expected = reference - time if known and node.get("complete") is not False else None
                if node["age_ns"] != expected:
                    problems.append(f"{node.get('path')}: age {node['age_ns']} != {expected}")
            for value in node.values():
                visit(value)
        elif isinstance(node, list):
            for item in node:
                visit(item)

    visit(doc)
    return problems


def reference_outside(out: str, started_ns: int, finished_ns: int) -> str | None:
    """Why the report's `age_reference_ns` is not the instant of this run, if it is not.

    Ages are checked against the report's own reference instant, so a report measuring
    from a stale instant (a snapshot's, say) with ages to match would pass that check.
    The reference must fall within the invocation that produced the report.
    """
    doc = parse(out)
    if doc is None:
        return None
    reference = doc.get("age_reference_ns")
    if reference is None:
        # Null only when the run's instant overflows i64, which no runbook run reaches;
        # a null reference would also make every null age pass the age check.
        return "age_reference_ns is missing"
    if started_ns <= reference <= finished_ns:
        return None
    return f"age_reference_ns {reference} outside the run [{started_ns}, {finished_ns}]"


def analyze_of(out: str) -> tuple[str, ...] | None:
    """The analyzers the engine enabled for this report, or None if it cannot be read.

    Read from the report's `request.analyze`, never from the arguments that asked for it:
    a content view implies its analyzer, so `--view documents` enables words analysis
    without any `--analyze`. A set re-derived from argv is a second copy of that rule,
    and the first such copy here drifted from the engine's.
    """
    analyze = ((parse(out) or {}).get("request") or {}).get("analyze")
    return tuple(analyze) if isinstance(analyze, list) else None


def _provenance(out: str) -> dict:
    return (parse(out) or {}).get("provenance") or {}


def source_of(out: str) -> str | None:
    """How the answer was produced: `cold_scan`, `warm_revalidate`, or `cache_only`."""
    return _provenance(out).get("source")


def content_source_of(out: str) -> str | None:
    """How the content tier was produced: `scanned`, `revalidated`, or a cache label.

    The report-level source says only how the entries were produced: after any metadata
    run has stored a snapshot, a content request reports `warm_revalidate` even when every
    content record was read again. Whether content was served is this tier's answer.
    """
    return ((_provenance(out).get("tiers") or {}).get("content") or {}).get("source")


def freshness_of(out: str) -> str | None:
    return _provenance(out).get("freshness")


def is_complete(out: str) -> bool | None:
    """Whether the report says its tree was fully observed; None if it cannot be read."""
    status = (parse(out) or {}).get("status") or {}
    complete = status.get("complete")
    return complete if isinstance(complete, bool) else None


def reject_unknown_flags(args: list[str], known: set[str]) -> None:
    unknown = [arg for arg in args if arg.startswith("--") and arg not in known]
    if unknown:
        raise SystemExit(f"unknown option: {' '.join(unknown)}")
