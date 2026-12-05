"""The soft-schema contract for a performance experiment, and how to build one.

An optimization loop only works if its record survives the session that produced it.
Six months later, the useful questions are "did anyone try this?", "what happened?",
and "why was it dropped?" — and the answer has to be findable without re-running
anything.

So every experiment is one Markdown artifact. The frontmatter carries the values a
tool reads: the hypothesis, the measured medians, the interval, the verdict. The body
carries the part no schema can hold: what the profile suggested, what was actually
tried, and why the number meant what we said it meant.

That split is the soft-schema practice. Numbers are promoted into YAML because the
ledger renderer consumes them; the reasoning stays prose because nothing consumes it
but a person. See `uvx softschema@latest docs guide`.

The model here is the source of truth for the contract. Compile it with:

    uvx softschema@latest compile benchmarks.realtree.experiment:Experiment \\
      --out docs/project/experiments/experiment.schema.yaml \\
      --contract fdu.performance:Experiment/v1
"""

from __future__ import annotations

from typing import Any, Dict, List, Literal, Mapping, Optional, Sequence

from pydantic import BaseModel, ConfigDict, Field, model_validator

CONTRACT = "fdu.performance:Experiment/v1"

#: How far ``verdict.change_pct`` may sit from the measurement it names, in percentage
#: points, before the record is rejected.
#:
#: One unit in the last digit the ledger prints (two decimals), so a verdict copied at
#: the precision a reader sees still validates and anything coarser does not: a headline
#: that would print differently from its measurement is a different number, not a
#: rounding. Every committed record was written by ``from_run`` from the same run field,
#: so the corpus matches exactly; the tolerance exists for a figure retyped from prose.
#: It is far below any figure that belongs to another job or metric, which is the defect
#: this guards: exp-116 once carried ``-99.9`` for a paired ``-2.158``, and exp-119
#: ``-99.919`` for ``+1.5``, both cross-job ratios that shipped because nothing compared
#: a verdict with its own results.
VERDICT_TOLERANCE_PCT = 0.01

#: ``baseline`` is a ledger entry with no candidate: it establishes the numbers later
#: experiments are measured against. ``blocked`` is a hypothesis we cannot test yet and
#: the reason why, which is worth recording so nobody re-derives the obstacle.
Decision = Literal["accepted", "rejected", "superseded", "blocked", "in-progress", "baseline"]

#: Which measured arm describes the product after the verdict. ``neither`` is for an
#: experiment whose verdict decided a claim about code that ships regardless of it, so
#: no arm it measured is the product's state.
Kept = Literal["candidate", "control", "neither"]


class Strict(BaseModel):
    model_config = ConfigDict(extra="forbid")


class MetricChange(Strict):
    """One metric's paired comparison between the control and the candidate."""

    control_median: float = Field(description="Control median, in the metric's own unit.")
    candidate_median: float = Field(description="Candidate median, same unit.")
    change_pct: float = Field(
        description="Paired median change, negative meaning the candidate is faster."
    )
    ci95_low_pct: Optional[float] = Field(
        default=None, description="Lower bound of the 95% bootstrap interval on change_pct."
    )
    ci95_high_pct: Optional[float] = Field(
        default=None, description="Upper bound of the 95% bootstrap interval."
    )
    control_p95_over_median: Optional[float] = Field(
        default=None,
        description=(
            "Control's right tail as a multiple of its own median: what a user waits "
            "through on a bad run, which no median can show. Optional because every "
            "artifact recorded before the field existed has none, not because a run "
            "may decline to report it."
        ),
    )
    candidate_p95_over_median: Optional[float] = Field(
        default=None,
        description=(
            "Candidate's tail spread, same unit and same caveat. The index tier "
            "measured 3.3x on a quiet host while its median moved 1.04x, so a change "
            "can halve the wait a user notices and register as nothing here, or the "
            "reverse. Campaign 2's structural experiment pre-registers a target on it."
        ),
    )
    significant: bool = Field(
        default=False,
        description=(
            "Deprecated alias of passes_acceptance, kept so artifacts recorded before "
            "the fields were split still validate. Read passes_acceptance instead."
        ),
    )
    passes_acceptance: bool = Field(
        default=False,
        description=(
            "Whether the whole interval lies below zero: the project's one-sided "
            "accept rule. False does NOT mean unchanged - a regression fails it too."
        ),
    )
    ci_excludes_zero: bool = Field(
        default=False,
        description=(
            "Whether the interval is clear of zero in either direction, i.e. the "
            "measurement says something rather than nothing."
        ),
    )
    direction: Literal["improved", "regressed", "unclear", "unknown"] = Field(
        default="unknown",
        description="Which way the evidence points, separate from whether we accept it.",
    )
    noninferiority: Literal["superior", "noninferior", "inferior", "inconclusive", "unknown"] = (
        Field(
            default="unknown",
            description="Separate +3% noninferiority classification; never an alias of superiority.",
        )
    )
    pairs: int = Field(default=0, ge=0, description="Trial pairs behind the comparison.")


class Qualification(Strict):
    """Fail-closed adaptive qualification derived from paired raw samples."""

    classification: Literal["superior", "noninferior", "inferior", "inconclusive"]
    campaign_stage: Literal["exploratory", "discovery", "held-out"]
    confirmable: bool
    noninferiority_margin_pct: float = 3.0
    resource_limits_pct: Dict[str, float] = Field(default_factory=dict)
    major_fault_delta_limit: float = 0.0
    resources: Dict[str, Literal["within-limit", "rejected", "inconclusive"]] = Field(
        default_factory=dict
    )
    reasons: List[str] = Field(default_factory=list)
    policy_stable: Optional[bool] = None
    policy_rule: Optional[str] = None


class JobResult(Strict):
    """What one measured job did, across every metric."""

    job: str = Field(description="Job id, for example cold-scan-index.")
    start_state: Literal["cold", "warm"] = Field(
        description="Whether a compatible fdu snapshot existed before the timed work."
    )
    invalid_samples: int = Field(
        default=0,
        ge=0,
        description="Trials the independent oracle rejected. Nonzero invalidates the job.",
    )
    metrics: Dict[str, MetricChange] = Field(
        default_factory=dict, description="Keyed by metric name, e.g. wall_ns."
    )
    qualification: Optional[Qualification] = None


class Complexity(Strict):
    """What the change costs to carry, which the accept rule cannot compute."""

    lines_changed: int = Field(ge=0, description="Net lines of production code touched.")
    new_dependencies: List[str] = Field(
        default_factory=list, description="Crates or packages added. Empty is the goal."
    )
    new_unsafe_blocks: int = Field(default=0, ge=0)
    new_failure_modes: List[str] = Field(
        default_factory=list,
        description="Ways this can now go wrong that it could not before.",
    )
    notes: str = Field(default="", description="Anything else that argues for or against.")


class Verdict(Strict):
    """The decision, the number it rests on, and the reason in one sentence."""

    decision: Decision
    primary_job: str = Field(description="The job the decision was taken on.")
    primary_metric: str = Field(default="wall_ns")
    change_pct: Optional[float] = Field(
        default=None, description="The headline paired median change."
    )
    threshold_pct: float = Field(
        default=-3.0, description="The bar a change had to clear to be worth carrying."
    )
    reason: str = Field(description="One sentence. Why this decision and not the other.")
    commit: Optional[str] = Field(
        default=None, description="Commit that landed it, or reverted it."
    )
    kept: Optional[Kept] = Field(
        default=None,
        description=(
            "Which measured arm is in the product after this verdict, which is what "
            "anything plotting the product's current cost must read. Omitted means "
            "what the decision implies: an accepted candidate is kept and every other "
            "decision leaves the control in place. State it when that is wrong: "
            "'control' for an accepted arm that never shipped, such as a build-profile "
            "screen the release profile did not adopt; 'candidate' for a rejected "
            "change that shipped anyway; 'neither' for an evidence stage whose verdict "
            "decided a claim about code that stays in the stack regardless, as exp-103 "
            "did for H86 on Linux. perf-record writes it explicitly on every new "
            "artifact so the claim is in the diff rather than implied."
        ),
    )


def kept_arm(verdict: Mapping[str, Any]) -> Optional[str]:
    """The arm that describes the product after a verdict, or ``None`` for no arm.

    One derivation for every reader. The projection, the recorder, and the validator
    all ask this rather than reading the decision themselves, so a record's stated
    ``kept`` cannot be honoured by one and ignored by another.

    Absent, an accepted candidate is kept and everything else leaves the control in
    place. ``superseded`` resolves to the control deliberately: a superseded candidate
    did ship briefly, but a later experiment replaced it, so the arm that describes
    the product's lasting state is the one it started from.
    """
    stated = verdict.get("kept")
    if stated == "neither":
        return None
    if stated in ("candidate", "control"):
        return str(stated)
    return "candidate" if verdict.get("decision") == "accepted" else "control"


def compares_two_builds(experiment: Mapping[str, Any]) -> bool:
    """Whether a record's two arms differ, in build or arguments, so its paired change is a
    change.

    One derivation for every reader, as :func:`kept_arm` is. It splits only baselines:
    every other decision is drawn as a comparison, as before, even where its two arms name
    the same binary and arguments (exp-107, for one). Most baselines measure one build
    against itself to set the numbers later work is judged by (exp-000, and the A/A cells
    exp-175 to exp-177), and a view shows one value for them. Some compare two builds and
    decide nothing: the end-to-end cells (exp-194, exp-195, exp-201) and the release
    standing (exp-202) measure one engine against an earlier one, and an instrumentation
    baseline measures the build that adds the counters (exp-075). Read as one arm, the
    ledger printed exp-202's 0.2.1 control, 208.6 ms, as the whole record of a 48% gain,
    and the page left its change blank.

    Read from the binaries the record names, not from its title: the arms are one
    configuration when they are the same binary, by hash, with the same arguments, so a
    baseline that runs one binary with two argument sets (exp-014) compares two. A
    baseline that names no binary hash keeps the one-arm reading.
    """
    verdict = experiment.get("verdict") or {}
    if verdict.get("decision") != "baseline":
        return True
    method = experiment.get("method") or {}
    control = method.get("control_binary") or {}
    candidate = method.get("candidate_binary") or {}
    if not control.get("sha256") or not candidate.get("sha256"):
        return False
    return (control["sha256"], list(control.get("args") or [])) != (
        candidate["sha256"],
        list(candidate.get("args") or []),
    )


class Subject(Strict):
    """What was measured, and on what.

    This is the reproducibility record. Someone re-running the experiment in a year
    needs to know whether they are looking at the same tree on comparable hardware,
    and a timing without that context is a number without a claim attached.

    Reproduction takes two things, and this record long carried only the first.

    **Identity.** The tree is pinned by content, not by name: ``tree_engine_digest``
    is the `fdu-index-record-v1` digest over every entry's path, kind, size, mtime,
    ctime, inode, and device. Two trees with that digest are the same tree in the
    same state. The path is never recorded — ``tree_root_id`` is its SHA-256, enough
    to tell two trees apart without disclosing where either lives.

    **Provenance.** Identity answers "is this the same tree?" and cannot answer
    "how do I get one?". ``tree_provenance`` answers the second, and
    ``tree_reconstructible`` says whether it is an answer at all: a generator
    command is, a live workspace never can be. Without this, a result is verifiable
    only by whoever still has the tree, and its subject-dependence is invisible —
    which is how exp-064's -13.40% was read as a general claim when it was evidence
    about one deep, sparse, generated tree.

    The two are checked differently, and conflating them sets an impossible bar.
    Re-running ``gen_tree.py`` reproduced exp-064's subject exactly on every shape
    field -- 17,041 entries, 1,045 directories, 15,977 files, 19 symlinks, depth 16,
    both byte totals -- and produced a different ``tree_engine_digest``, because that
    digest binds inode, device, mtime and ctime. Shape is what a timing rests on and
    what provenance can promise; the digest pins one instance and is how you check a
    tree you still have.

    The shape fields already carry more than they are usually read for.
    ``tree_apparent_bytes`` far exceeding ``tree_allocated_bytes`` means sparse
    files, so per-file read cost is near zero and any per-file bookkeeping saving
    looks larger than it will on dense content; ``tree_max_depth`` sets how many
    ancestors a per-file walk touches. Both decide what a content-tier number
    transfers to.
    """

    tree_label: str
    tree_root_id: str = Field(description="SHA-256 of the tree's path. Never the path.")
    tree_provenance: str = Field(
        default="",
        description=(
            "How this tree was obtained, precisely enough to obtain it again: the "
            "generator command with its arguments, the clone source and revision, or "
            "the reason no recipe exists. Empty means the run did not record it, "
            "which is itself a finding about that artifact."
        ),
    )
    tree_reconstructible: bool = Field(
        default=False,
        description=(
            "Whether following tree_provenance yields a tree of the same shape: the "
            "same counts, sizes, depth and layout, which is what a timing comparison "
            "rests on. Not the same tree_engine_digest -- that binds inode, device, "
            "mtime and ctime, so a regenerated tree never matches one and a copied "
            "one rarely does. False for a live workspace or an unpinned clone: the "
            "result stays evidence, but only its author can ever re-run it."
        ),
    )
    tree_engine_digest: str = Field(
        default="",
        description="fdu-index-record-v1 digest of the whole tree; pins exact content.",
    )
    tree_entries: int = Field(ge=0)
    tree_directories: int = Field(ge=0)
    tree_files: int = Field(default=0, ge=0)
    tree_symlinks: int = Field(default=0, ge=0)
    tree_apparent_bytes: int = Field(ge=0)
    tree_allocated_bytes: int = Field(default=0, ge=0)
    tree_max_depth: int = Field(ge=0)
    tree_mutated_during_run: bool = Field(
        default=False,
        description="True invalidates the whole experiment; the tree moved mid-run.",
    )
    host_cpu: str = Field(default="")
    host_arch: str = Field(default="")
    host_cores: int = Field(default=0, ge=0)
    host_performance_cores: int = Field(
        default=0, ge=0, description="Big cores, where they are distinguishable."
    )
    host_efficiency_cores: int = Field(default=0, ge=0)
    host_memory_bytes: int = Field(default=0, ge=0)
    host_system: str = Field(default="")
    filesystem: str = Field(default="")
    host_virtualization: str = Field(
        default="",
        description=(
            "bare-metal or virtualized. Decides what a cold sample can mean: a "
            "hypervisor's page cache sits under the guest's, so dropping the guest's "
            "does not reach the disk. Empty means the run did not record it."
        ),
    )
    os_cache: str = Field(
        default="warm-steady",
        description="Page-cache condition. Dropping it needs root, so say which it was.",
    )


class Binary(Strict):
    """A measured artifact, identified by content rather than by where it sat."""

    name: str
    sha256: str = Field(default="", description="Of the binary itself, not its source.")
    size_bytes: int = Field(default=0, ge=0)
    args: List[str] = Field(
        default_factory=list,
        description="Flags this variant carried, e.g. a thread count.",
    )


class Method(Strict):
    trials: int = Field(ge=1)
    warmups: int = Field(ge=0)
    interleaved: bool = Field(
        default=True, description="Variants alternated per ordinal rather than run in blocks."
    )
    control: str = Field(description="What the candidate was compared against.")
    candidate: str = Field(description="What changed.")
    control_binary: Optional[Binary] = Field(default=None)
    candidate_binary: Optional[Binary] = Field(default=None)
    toolchain: str = Field(default="", description="Compiler version the binaries were built with.")
    build_profile: str = Field(
        default="release",
        description="Cargo profile. Timing evidence only ever comes from release.",
    )
    campaign_stage: Literal["exploratory", "discovery", "held-out"] = "exploratory"
    confidence_interval: str = ""
    stopping_rule: str = ""
    run_artifact: Optional[str] = Field(
        default=None, description="Path to the raw run JSON this was derived from."
    )


class ReferenceTool(Strict):
    """A third-party tool measured on the same tree, for calibration only."""

    name: str
    wall_ns_median: float
    argv: List[str] = Field(default_factory=list)


class Experiment(Strict):
    """One turn of the performance loop, from hypothesis to verdict."""

    id: str = Field(pattern=r"^exp-\d{3}$", description="Stable identifier, e.g. exp-002.")
    title: str
    date: str = Field(pattern=r"^\d{4}-\d{2}-\d{2}$")
    hypotheses: List[str] = Field(
        default_factory=list,
        description="Hypothesis ids from the performance-loop guide, e.g. H1.",
    )
    subject: Subject
    method: Method
    results: List[JobResult] = Field(default_factory=list)
    reference_tools: List[ReferenceTool] = Field(default_factory=list)
    complexity: Complexity
    verdict: Verdict

    @model_validator(mode="after")
    def _verdict_rests_on_its_own_measurement(self) -> "Experiment":
        """Refuse a headline the record's own results do not support.

        ``verdict.change_pct`` is the paired effect of ``primary_metric`` in the
        results entry for ``primary_job``; the ledger and the chart both print it as
        that. Nothing checked it. Twice a cross-job ratio was written there instead
        and shipped green, because the drift gates only prove the generated views
        match the record: regenerate and a wrong figure is laundered into every view
        at once. This check is the one that regeneration cannot satisfy, because it
        compares the record with itself.

        A verdict may decline to state a headline -- a baseline has no comparison --
        and ``None`` is never a wrong number. But a stated figure has to name a
        measured job and metric and agree with them within
        :data:`VERDICT_TOLERANCE_PCT`.
        """
        verdict = self.verdict
        if not self.results:
            if verdict.change_pct is not None:
                raise ValueError(
                    f"verdict.change_pct {verdict.change_pct} rests on no measurement: "
                    "results is empty"
                )
            return self
        by_job = {result.job: result for result in self.results}
        job = by_job.get(verdict.primary_job)
        if job is None:
            raise ValueError(
                f"verdict.primary_job {verdict.primary_job!r} is not a job this record "
                f"measured; results hold {', '.join(sorted(by_job)) or 'none'}"
            )
        measured = job.metrics.get(verdict.primary_metric)
        if measured is None:
            # An inconclusive job can have arm summaries without any paired result.
            # Preserve its invalid count with no claimed change. Other missing
            # metrics and accepted verdicts still require measurements.
            if (
                verdict.change_pct is None
                and verdict.primary_metric in LEDGER_METRICS
                and not job.metrics
                and job.invalid_samples
                and verdict.decision != "accepted"
            ):
                return self
            raise ValueError(
                f"verdict.primary_metric {verdict.primary_metric!r} was not measured for "
                f"{verdict.primary_job!r}; it holds {', '.join(sorted(job.metrics)) or 'none'}"
            )
        if verdict.change_pct is None:
            return self
        if abs(verdict.change_pct - measured.change_pct) > VERDICT_TOLERANCE_PCT:
            raise ValueError(
                f"verdict.change_pct {verdict.change_pct} is not the paired "
                f"{verdict.primary_metric} change for {verdict.primary_job!r}, which is "
                f"{measured.change_pct} (tolerance {VERDICT_TOLERANCE_PCT} points): the "
                "headline belongs to a different job, metric, or arithmetic"
            )
        return self

    @model_validator(mode="after")
    def _kept_arm_is_one_the_verdict_can_name(self) -> "Experiment":
        """A baseline has no candidate distinct from its control, so it cannot keep one."""
        if self.verdict.decision == "baseline" and self.verdict.kept == "candidate":
            raise ValueError(
                "verdict.kept 'candidate' on a baseline: a baseline measures one binary "
                "against itself and has no candidate arm to keep"
            )
        return self

    @model_validator(mode="after")
    def _an_accept_rests_on_a_cell_with_no_invalid_sample(self) -> "Experiment":
        """Refuse ``accepted`` when the primary job recorded any invalid sample.

        The accept rule requires that no sample was invalidated; a cell with one is
        inconclusive and is rerun whole. The recorder refuses such an accept from the
        run, where every variant of the job is visible; this is the same rule on the
        record, so a caller of :func:`from_run` or a hand edit cannot write one either.
        """
        if self.verdict.decision != "accepted":
            return self
        for result in self.results:
            if result.job == self.verdict.primary_job and result.invalid_samples:
                raise ValueError(
                    f"verdict.decision 'accepted' on {result.job!r}, which recorded "
                    f"{result.invalid_samples} invalid samples: an accept needs a cell "
                    "with none, and this one is inconclusive until it is rerun whole"
                )
        return self


# --------------------------------------------------------------------------------
# Building an artifact from a measurement run
# --------------------------------------------------------------------------------

#: Metrics promoted into the frontmatter. The run JSON holds every metric for every
#: trial; the artifact holds the ones a reader compares experiments on. Promoting all
#: of them would make the artifact unreadable without making it more useful.
LEDGER_METRICS = (
    "wall_ns",
    "component_ns",
    "cpu_ns",
    "user_cpu_ns",
    "system_cpu_ns",
    "blocked_ns",
    "peak_rss_bytes",
)


def _flags_from_interval(low: Any, high: Any) -> Dict[str, Any]:
    """Evidence flags computed from the 95% interval alone.

    Deriving rather than copying is what lets a run recorded before the fields were
    split produce a correct artifact: the bounds are the ground truth, and the flags
    are a reading of them.
    """
    if low is None or high is None:
        return {"ci_excludes_zero": False, "direction": "unknown"}
    if high < 0:
        return {"ci_excludes_zero": True, "direction": "improved"}
    if low > 0:
        return {"ci_excludes_zero": True, "direction": "regressed"}
    return {"ci_excludes_zero": False, "direction": "unclear"}


def _binary(run: Mapping[str, Any], name: str) -> Dict[str, Any]:
    identity = (run.get("variants") or {}).get(name) or {}
    return {
        "name": name,
        "sha256": identity.get("sha256", ""),
        "size_bytes": identity.get("size_bytes", 0),
        "args": list(identity.get("args") or []),
    }


def from_run(
    run: Mapping[str, Any],
    *,
    experiment_id: str,
    title: str,
    hypotheses: Sequence[str],
    control: str,
    candidate: str,
    complexity: Mapping[str, Any],
    verdict: Mapping[str, Any],
    run_artifact: Optional[str] = None,
    control_variant: Optional[str] = None,
    candidate_variant: Optional[str] = None,
    tree_provenance: str = "",
    tree_reconstructible: bool = False,
) -> Dict[str, Any]:
    """Derive an experiment payload from a measurement run document.

    Everything measurable is read from the run rather than retyped, so the ledger
    cannot drift from the data. What the caller supplies is exactly what the run
    cannot know: which hypothesis this tested, what it cost in complexity, what
    a person decided, and where the tree came from.

    That last one is why ``tree_provenance`` is a parameter and not a measurement.
    A run can fingerprint the tree it walked but has no way to learn the command
    that built it, so nothing but the recorder can supply it — and for sixty-five
    artifacts nothing did.

    Raises:
        ValueError: if ``tree_reconstructible`` is set without a ``tree_provenance``
            to follow. That pair is never true together, and it renders as a rebuild
            recipe the record does not hold.
    """
    if tree_reconstructible and not str(tree_provenance).strip():
        raise ValueError(
            "tree_reconstructible needs a tree_provenance to follow: reconstructible "
            "means following the recipe yields a tree of the same shape, so a run with "
            "no recipe cannot be one"
        )
    # Declaration order decides which variant is the control, and it is recorded
    # explicitly because the run document sorts its keys. Falling back to the mapping
    # order would silently invert the comparison on an older run.
    variants = list(run.get("variant_order") or run["variants"])
    control_name = control_variant or variants[0]
    candidate_name = candidate_variant or (variants[1] if len(variants) > 1 else variants[0])

    tree = run["tree"]
    host = run["host"]
    conditions = run["conditions"]

    results: List[Dict[str, Any]] = []
    for job_id, job in run["jobs"].items():
        statistics = run["statistics"][job_id]
        comparison = statistics["comparisons"].get(f"{candidate_name}_vs_{control_name}")
        metrics: Dict[str, Any] = {}
        for metric in LEDGER_METRICS:
            control_summary = statistics["variants"][control_name]["metrics"].get(metric)
            candidate_summary = statistics["variants"][candidate_name]["metrics"].get(metric)
            if not control_summary or not candidate_summary:
                continue
            entry = (comparison or {}).get("metrics", {}).get(metric)
            if control_name != candidate_name and (
                entry is None or entry.get("median_change_pct") is None
            ):
                continue
            entry = entry or {}
            interval = entry.get("ci95_change_pct") or [None, None]
            metrics[metric] = {
                "control_median": float(control_summary["median"]),
                "candidate_median": float(candidate_summary["median"]),
                # Read off each arm's own distribution rather than the paired
                # comparison: a tail is a property of one arm's runs, and pairing
                # deltas would describe how the tails moved together, which is not what
                # a user waits through.
                "control_p95_over_median": control_summary.get("p95_over_median"),
                "candidate_p95_over_median": candidate_summary.get("p95_over_median"),
                "change_pct": float(entry.get("median_change_pct") or 0.0),
                "ci95_low_pct": interval[0],
                "ci95_high_pct": interval[1],
                "significant": bool(entry.get("significant", False)),
                "passes_acceptance": bool(
                    entry.get("passes_acceptance", entry.get("significant", False))
                ),
                # Derived from the interval, never defaulted. A run recorded before the
                # fields were split carries neither key, and writing `false`/`unknown`
                # into the artifact would contradict the very bounds sitting beside them
                # — an artifact that validates while its own flags disagree with its own
                # interval is worse than one that lacks the fields.
                **_flags_from_interval(interval[0], interval[1]),
                "noninferiority": entry.get("noninferiority", "unknown"),
                "pairs": int(entry.get("pairs", 0)),
            }
        raw_qualification = (comparison or {}).get("qualification")
        policy_stability = (comparison or {}).get("policy_stability")
        qualification = None
        if isinstance(raw_qualification, Mapping):
            qualification = dict(raw_qualification)
            qualification["policy_stable"] = (
                policy_stability.get("stable") if isinstance(policy_stability, Mapping) else None
            )
            qualification["policy_rule"] = (
                policy_stability.get("rule") if isinstance(policy_stability, Mapping) else None
            )
        results.append(
            {
                "job": job_id,
                "start_state": job["start_state"],
                "invalid_samples": (
                    statistics["variants"][control_name]["invalid"]
                    + statistics["variants"][candidate_name]["invalid"]
                ),
                "metrics": metrics,
                "qualification": qualification,
            }
        )

    references = [
        {
            "name": name,
            "wall_ns_median": float(entry["wall_ns"]["median"]),
            "argv": list(entry.get("argv", [])),
        }
        for name, entry in (run.get("reference_tools") or {}).items()
        if entry.get("wall_ns")
    ]

    return {
        "id": experiment_id,
        "title": title,
        "date": run["started_utc"][:10],
        "hypotheses": list(hypotheses),
        "subject": {
            "tree_label": tree["label"],
            "tree_root_id": tree["root_id"],
            "tree_engine_digest": tree.get("engine_digest", ""),
            "tree_provenance": tree_provenance,
            "tree_reconstructible": bool(tree_reconstructible),
            "tree_entries": tree["counts"]["total"],
            "tree_directories": tree["counts"]["directories"],
            "tree_files": tree["counts"].get("files", 0),
            "tree_symlinks": tree["counts"].get("symlinks", 0),
            "tree_apparent_bytes": tree["sizes"]["apparent_bytes"],
            "tree_allocated_bytes": tree["sizes"].get("allocated_bytes", 0),
            "tree_max_depth": tree["max_depth"],
            "tree_mutated_during_run": bool(run["tree_mutated_during_run"]),
            "host_cpu": host.get("cpu_model") or host.get("system", ""),
            "host_arch": host.get("arch", ""),
            "host_cores": host.get("cpu_count") or 0,
            "host_performance_cores": host.get("performance_cores") or 0,
            "host_efficiency_cores": host.get("efficiency_cores") or 0,
            "host_memory_bytes": host.get("memory_bytes") or 0,
            "host_system": f"{host.get('system', '')} {host.get('release', '')}".strip(),
            "filesystem": host.get("filesystem") or "",
            "host_virtualization": host.get("virtualization") or "",
            "os_cache": conditions["os_cache"],
        },
        "method": {
            "trials": conditions["trials"],
            "warmups": conditions["warmups"],
            "interleaved": bool(conditions["interleaved"]),
            "control": control,
            "candidate": candidate,
            "control_binary": _binary(run, control_name),
            "candidate_binary": _binary(run, candidate_name),
            "toolchain": host.get("toolchain", ""),
            "build_profile": "release",
            "campaign_stage": conditions.get("campaign_stage", "exploratory"),
            "confidence_interval": conditions.get("confidence_interval", ""),
            "stopping_rule": conditions.get("stopping_rule", ""),
            "run_artifact": run_artifact,
        },
        "results": results,
        "reference_tools": references,
        "complexity": dict(complexity),
        "verdict": dict(verdict),
    }
