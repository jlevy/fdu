"""Strict downstream-consumer fixture; this file is type-checked, not executed."""

import io
from datetime import datetime
from pathlib import Path

import fdu
from fdu import opened

index: fdu.Index = fdu.open(
    Path("."),
    cache=fdu.CachePolicy.OFF,
    scan=fdu.ScanOptions(one_filesystem=True),
)
report: fdu.Report = index.report(
    fdu.Query(
        views=(fdu.View.SUMMARY, fdu.View.TYPES),
        selection=fdu.Selection(limit=10, size=fdu.SizeMetric.APPARENT),
    )
)

complete: bool = report.status.complete
freshness: fdu.Freshness = report.provenance.freshness
for section in report.sections:
    view: fdu.View = section.view
    print(view, complete, freshness)

rollup: fdu.RollUp = index.total()
file_count: int = rollup.files
index_freshness: fdu.Freshness = index.freshness
print(file_count, index_freshness)

tree_report: fdu.Report = index.report(fdu.Query(views=(fdu.View.TREE,)))
reference_at: datetime | None = tree_report.age_reference_at
for tree_section in tree_report.sections:
    if isinstance(tree_section, fdu.TreeSection) and tree_section.tree is not None:
        node: fdu.TreeNode = tree_section.tree
        activity: int | None = node.time_ns
        listed: bool | None = node.complete
        age: int | None = node.age_ns
        changed: datetime | None = node.time_at
        print(reference_at, activity, listed, age, changed)

several: fdu.Report = fdu.report([Path("docs"), "src"], cache=fdu.CachePolicy.OFF)
one_root: Path | None = several.root
labelled: tuple[fdu.ReportRoot, ...] | None = several.roots
for several_section in several.sections:
    if isinstance(several_section, fdu.TreeSection):
        total: fdu.TreeTotal | None = several_section.total
        trees: tuple[fdu.RootTree, ...] = several_section.trees
        print(one_root, labelled, total, trees)
    elif isinstance(several_section, fdu.FilesSection) and labelled is not None:
        for row in several_section.files:
            if row.root is not None:
                print(labelled[row.root].path / row.path)

prepared: fdu.PreparedGraph = fdu.prepare_graph(
    [Path("docs"), "src"], analysis=fdu.AnalysisOptions("metrics")
)
capture_snapshot: str = prepared.snapshot
captured_report: fdu.Report = prepared.report()
prepared.write_metadata(Path("inventory.jsonl"))
prepared.write_metadata(Path("inventory.json"), format=fdu.Format.JSON)
sink = io.BytesIO()
prepared.write_metadata_to(sink, format=fdu.Format.JSONL)
graph_limits = fdu.ExtractionLimits(max_file_bytes=4096, max_entities_per_file=64)
graph_totals: fdu.GraphExportReport = prepared.write_graph(
    Path("code-graph.json"),
    format=fdu.Format.JSON,
    use_structure_cache=True,
    languages=("python", "rust"),
    limits=graph_limits,
)
stream_totals: fdu.GraphExportReport = prepared.write_graph_to(
    sink,
    format=fdu.Format.JSONL,
    include_metrics=True,
    use_structure_cache=True,
    languages=("python", "rust"),
    limits=graph_limits,
)
struct_unit: fdu.ContentUnit = fdu.ContentUnit.STRUCTURE
print(
    capture_snapshot,
    captured_report.scanned.files,
    graph_totals.entities,
    stream_totals.schema,
    struct_unit,
)

registry: str = '[[kind]]\nid = "notes"\nfamily = "prose"\nextensions = ["md"]\n'
live: opened.OpenedIndex = opened.OpenedIndex.open(
    Path("."), opened.OpenedOptions(max_files=10_000, type_rules=registry)
)
portable_target: fdu.PortablePath = fdu.PortablePath.parse("pyproject.toml")
live_read: opened.ReadResponse = live.read(
    opened.Lookup(portable_target),
    opened.Lookup.portable("pyproject.toml"),
    opened.Lookup.native("pyproject.toml"),
    opened.Lookup("pyproject.toml"),
    opened.LookupMany((portable_target, "pyproject.toml"), shape=opened.RowShape.FULL),
    opened.Tree(page=opened.Page(limit=20, max_work=10_000)),
    opened.Flat(page=opened.Page(limit=opened.MAX_PAGE_ROWS, max_work=opened.MAX_PAGE_WORK)),
    opened.Tree("src", depth=opened.Bound.ALL, include_ignored=False),
    opened.Tree(depth=2),
    opened.Flat(
        filter=fdu.Filter(
            kinds=(fdu.EntryKind.FILE,),
            max_size=1_000_000,
            ignored=fdu.IgnoredEntries.EXCLUDE,
            names=(fdu.NamePredicate.logical_extension(".py"),),
            subtree=fdu.SubtreeScope(portable_target, include_self=False),
            directory_metrics=fdu.DirectoryMetricBasis.OWN,
        ),
        shape=opened.RowShape.COMPACT_WITH_IGNORED_FROM,
    ),
    opened.Diagnostics(),
)
live_cursor: opened.EngineVersion = live_read.change_cursor
projection_bound: int = opened.MAX_READ_PROJECTIONS
lookup_bound: int = opened.MAX_LOOKUP_PATHS
poll: opened.ChangePoll = live.changes(
    live_cursor,
    timeout=0.1,
    cancel=opened.ChangeCancel(),
    max_commits=8,
    detail=opened.ChangeDetail.IMPACT,
)
obs: opened.ObservationState = poll.state.observation
head: opened.EngineVersion = poll.head_version
ext_level: fdu.ExtensionLevel = fdu.ExtensionLevel.LOGICAL
prefix: fdu.PortablePathPrefix = fdu.PortablePathPrefix.parse("src")
print(poll.state.phase, obs.kind, head.sequence, projection_bound, lookup_bound, ext_level, prefix)
live.close()
