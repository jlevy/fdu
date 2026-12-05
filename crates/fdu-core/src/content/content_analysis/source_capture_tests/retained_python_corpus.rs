//! External qualification of the private producer slot, through one real Index.

use std::env;
use std::io::{self, BufWriter, Write as _};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::Serialize;

use crate::Index;
use crate::content::content_python_declarations::{
    DependencyAlias, DependencyKind, ImportBaseBinding, PythonAdmissionLimits, PythonClassBase,
    PythonDeclaration, PythonDeclarationKind, PythonDependency, PythonImportBase,
    PythonImportFacts, PythonPreparation, PythonProducer,
};
use crate::content::{AnalysisApplyOutcome, AnalysisCandidate, AnalyzerId, ContentIndex};
use crate::report_format::shared_capture_probe::{GraphEncoding, RetainedPythonReportJoin};

use super::retained_python_authored_targets::collect_authored_base_targets;
use super::retained_python_module_cycles::{
    CycleCoverage, CycleGraph, CycleGraphBuilder, CycleLimits,
};
use super::retained_python_modules::{
    CapturedModuleRoot, ModuleChoice, ModuleOutcome, parse_import_root,
};
use super::retained_python_prerequisites::{
    ImporterIdentity, ModulePrerequisites, importer_identity, qualify_prerequisites,
};
use super::retained_python_tests::PRODUCER;
use super::verified_parser_client::{
    MAX_FACTS, REQUEST_BYTES, WorkerProjection, observe_retained_python, retained_worker_from,
};
use super::verified_source_replay::{Corpus, required_path, scan_corpus, source_name};

mod graph_revisions;

type Row<'a> = (&'static str, &'a str, Option<u32>, u32, u32, u32, u32, u32);

const GRAPH_PRODUCER: PythonProducer = PythonProducer {
    analyzer: AnalyzerId("ruff-python-parser-0.0.23/py312/class-graph"),
    ..PRODUCER
};

const IMPORT_GRAPH_PRODUCER: PythonProducer = PythonProducer {
    analyzer: AnalyzerId("ruff-python-parser-0.0.23/py312/import-graph-facts"),
    ..PRODUCER
};

const DEPENDENCY_PRODUCER: PythonProducer = PythonProducer {
    analyzer: AnalyzerId("ruff-python-parser-0.0.23/py312/import-dependency-facts"),
    ..PRODUCER
};

#[derive(Serialize)]
struct CaptureRecord<'a> {
    record: &'static str,
    file: &'a str,
    file_key: &'a str,
    status: &'static str,
    bytes: usize,
    source: &'a str,
    declarations: Vec<Row<'a>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    class_bases: Option<&'a [PythonClassBase]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    import_facts: Option<&'a PythonImportFacts>,
}

fn positive_limit(variable: &str) -> io::Result<usize> {
    env::var(variable)
        .ok()
        .and_then(|value| value.parse().ok())
        .filter(|value| *value > 0)
        .ok_or_else(|| io::Error::other(format!("{variable} must be a positive integer")))
}

fn write_line(output: &mut dyn io::Write, record: &impl Serialize) -> io::Result<()> {
    serde_json::to_writer(&mut *output, record).map_err(io::Error::other)?;
    output.write_all(b"\n")
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ModuleProjection {
    Bases,
    Written,
    Prerequisites,
    Cycles,
    AuthoredTargets,
    AuthoredGraph(GraphEncoding),
    UnlinkedGraph,
}

struct ModuleRequest {
    root: PathBuf,
    metadata_entries: usize,
    projection: ModuleProjection,
    cycle_limits: Option<CycleLimits>,
}

impl ModuleRequest {
    fn from_env(projection: ModuleProjection) -> io::Result<Self> {
        let text = env::var("FDU_RETAINED_PYTHON_IMPORT_ROOT").map_err(io::Error::other)?;
        let cycle_limits = if matches!(
            projection,
            ModuleProjection::Cycles
                | ModuleProjection::AuthoredTargets
                | ModuleProjection::AuthoredGraph(_)
        ) {
            Some(CycleLimits {
                vertices: positive_limit("FDU_RETAINED_PYTHON_CYCLE_VERTICES")?,
                occurrences: positive_limit("FDU_RETAINED_PYTHON_CYCLE_OCCURRENCES")?,
                edges: positive_limit("FDU_RETAINED_PYTHON_CYCLE_EDGES")?,
                key_bytes: positive_limit("FDU_RETAINED_PYTHON_CYCLE_KEY_BYTES")?,
                traversal_words: positive_limit("FDU_RETAINED_PYTHON_CYCLE_TRAVERSAL_WORDS")?,
            })
        } else {
            None
        };
        Ok(Self {
            root: parse_import_root(&text)?,
            metadata_entries: positive_limit("FDU_RETAINED_PYTHON_METADATA_ENTRIES")?,
            projection,
            cycle_limits,
        })
    }
}

#[derive(Serialize)]
struct ObservedImport<'a> {
    class_start: u32,
    base_ordinal: u32,
    level: u32,
    requested_module: Option<&'a str>,
    #[serde(flatten)]
    choice: ModuleChoice,
}

#[derive(Serialize)]
struct ImportModuleRow<'a, Lookup> {
    record: &'static str,
    file: &'a str,
    lookups: Vec<Lookup>,
}

#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
enum LoadRole {
    ImportAlias,
    FromModule,
    PossibleFromMember,
}

#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
enum MemberExclusion {
    Star,
    UnqualifiedPackage,
}

#[derive(Serialize)]
struct WrittenModuleLookup<'a> {
    role: LoadRole,
    statement_span: [u32; 2],
    owner: Option<u32>,
    requested_module: Option<&'a str>,
    level: u32,
    alias: Option<&'a DependencyAlias>,
    choice: Option<ModuleChoice>,
    exclusion: Option<MemberExclusion>,
}

impl WrittenModuleLookup<'_> {
    fn possible_member(&self) -> bool {
        matches!(self.role, LoadRole::PossibleFromMember)
    }

    fn has_unqualified_local_choice(&self) -> bool {
        // An exact absent conditional source member may be an attribute. An
        // external target is outside this inventory. Neither is a known edge.
        matches!(self.exclusion, Some(MemberExclusion::Star))
            || self.choice.as_ref().is_some_and(|choice| {
                choice.outcome == ModuleOutcome::Unsupported
                    || (!self.possible_member() && choice.outcome == ModuleOutcome::MissingLocal)
            })
    }
}

#[derive(Serialize)]
struct PrerequisiteLookup<'row, 'facts> {
    #[serde(flatten)]
    lookup: &'row WrittenModuleLookup<'facts>,
    #[serde(flatten)]
    prerequisites: ModulePrerequisites<'row>,
}

#[derive(Serialize)]
struct PrerequisiteSourceRow<'row, 'facts> {
    record: &'static str,
    file: &'row str,
    importer: ImporterIdentity,
    lookups: Vec<PrerequisiteLookup<'row, 'facts>>,
}

#[derive(Serialize)]
struct CycleRow {
    record: &'static str,
    graph: CycleGraph,
}

fn written_module_lookups<'a>(
    resolver: &CapturedModuleRoot<'_>,
    importer: &Path,
    dependencies: &'a [PythonDependency],
) -> io::Result<Vec<WrittenModuleLookup<'a>>> {
    let mut lookups = Vec::new();
    for PythonDependency(kind, requested, level, owner, start, end, aliases) in dependencies {
        let mut push = |role, alias, choice, exclusion| {
            lookups.push(WrittenModuleLookup {
                role,
                statement_span: [*start, *end],
                owner: *owner,
                requested_module: requested.as_deref(),
                level: *level,
                alias,
                choice,
                exclusion,
            });
        };
        match kind {
            DependencyKind::Import => {
                for alias in aliases {
                    let choice = resolver.resolve(importer, 0, Some(alias.0.as_ref()))?;
                    push(LoadRole::ImportAlias, Some(alias), Some(choice), None);
                }
            }
            DependencyKind::FromImport => {
                let choice = resolver.resolve(importer, *level, requested.as_deref())?;
                let package =
                    if choice.represents_package() { choice.module.clone() } else { None };
                push(LoadRole::FromModule, None, Some(choice), None);
                for alias in aliases {
                    let (choice, exclusion) = if alias.0.as_ref() == "*" {
                        (None, Some(MemberExclusion::Star))
                    } else if let Some(package) = &package {
                        let module = format!("{package}.{}", alias.0);
                        (Some(resolver.resolve(importer, 0, Some(&module))?), None)
                    } else {
                        (None, Some(MemberExclusion::UnqualifiedPackage))
                    };
                    push(LoadRole::PossibleFromMember, Some(alias), choice, exclusion);
                }
            }
        }
    }
    Ok(lookups)
}

fn write_import_modules(
    index: &Arc<Index>,
    prepared: &PythonPreparation,
    candidates: &[(String, AnalysisCandidate)],
    request: &ModuleRequest,
    worker_starts: usize,
    output: &mut dyn io::Write,
) -> io::Result<()> {
    let resolver = CapturedModuleRoot::new(index, &request.root, request.metadata_entries)?;
    let report = matches!(
        request.projection,
        ModuleProjection::Prerequisites
            | ModuleProjection::Cycles
            | ModuleProjection::AuthoredTargets
            | ModuleProjection::AuthoredGraph(_)
            | ModuleProjection::UnlinkedGraph
    )
    .then(|| RetainedPythonReportJoin::from_snapshot(Arc::clone(index)))
    .transpose()?;
    let graph_paths = || candidates.iter().map(|(_, candidate)| &candidate.relative_path);
    if request.projection == ModuleProjection::UnlinkedGraph {
        return report
            .ok_or_else(|| io::Error::other("missing captured report"))?
            .write_captured_class_graph(prepared, graph_paths(), None, output);
    }
    let linked_graph = matches!(request.projection, ModuleProjection::AuthoredGraph(_));
    let mut cycles = request.cycle_limits.map(CycleGraphBuilder::new);
    let metadata = resolver.metadata();
    let metadata_entries = metadata.len();
    for row in metadata {
        let row = row?;
        if !linked_graph {
            write_line(output, &row)?;
        }
    }
    let mut lookup_count = 0_usize;
    let content = index.content().ok_or_else(|| io::Error::other("content disappeared"))?;
    for (file, candidate) in candidates {
        let retained =
            content.python_file(&candidate.relative_path, prepared).map_err(|reason| {
                io::Error::other(format!("{file}: no retained result: {reason:?}"))
            })?;
        let facts =
            retained.import_facts().ok_or_else(|| io::Error::other("import facts missing"))?;
        let lookups = if request.projection == ModuleProjection::Bases {
            let mut lookups = Vec::new();
            for base in &facts.bases {
                let ImportBaseBinding::Import { module, level, .. } = &base.binding else {
                    continue;
                };
                let requested_module = module.as_deref();
                let choice =
                    resolver.resolve(&candidate.relative_path, *level, requested_module)?;
                lookups.push(ObservedImport {
                    class_start: base.class_start,
                    base_ordinal: base.base_ordinal,
                    level: *level,
                    requested_module,
                    choice,
                });
            }
            let count = lookups.len();
            write_line(output, &ImportModuleRow { record: "source", file, lookups })?;
            count
        } else {
            let dependencies = facts
                .dependencies
                .as_deref()
                .ok_or_else(|| io::Error::other("retained written import dependencies missing"))?;
            let lookups =
                written_module_lookups(&resolver, &candidate.relative_path, dependencies)?;
            let count = lookups.len();
            if let Some(report) = &report {
                let importer =
                    importer_identity(&resolver, report, &request.root, &candidate.relative_path)?;
                let rows = lookups
                    .iter()
                    .map(|lookup| {
                        let prerequisites = qualify_prerequisites(
                            lookup.choice.as_ref(),
                            &importer,
                            report,
                            &request.root,
                        )?;
                        Ok(PrerequisiteLookup { lookup, prerequisites })
                    })
                    .collect::<io::Result<Vec<_>>>()?;
                if let Some(cycles) = &mut cycles {
                    let from = importer.cycle_key();
                    if let Some(key) = from {
                        let coverage = if lookups
                            .iter()
                            .any(WrittenModuleLookup::has_unqualified_local_choice)
                        {
                            CycleCoverage::Incomplete
                        } else {
                            CycleCoverage::Qualified
                        };
                        cycles.add_importer(key, coverage)?;
                    }
                    for row in &rows {
                        cycles.add_lookup(
                            from,
                            row.lookup.possible_member(),
                            row.prerequisites.cycle_destination(),
                            row.prerequisites.cycle_initializers(),
                        )?;
                    }
                }
                if !linked_graph {
                    write_line(
                        output,
                        &PrerequisiteSourceRow { record: "source", file, importer, lookups: rows },
                    )?;
                }
            } else {
                write_line(output, &ImportModuleRow { record: "source", file, lookups })?;
            }
            count
        };
        lookup_count = lookup_count
            .checked_add(lookups)
            .ok_or_else(|| io::Error::other("Python lookup count overflow"))?;
    }
    if let Some(cycles) = cycles {
        let graph = cycles.finish()?;
        if linked_graph || request.projection == ModuleProjection::AuthoredTargets {
            let report = report.ok_or_else(|| io::Error::other("missing captured report"))?;
            let proof = collect_authored_base_targets(
                &resolver,
                &report,
                &request.root,
                &graph,
                prepared,
                candidates,
            )?;
            if let ModuleProjection::AuthoredGraph(encoding) = request.projection {
                let links = proof.into_graph_links()?;
                return report.write_captured_graph_as(
                    prepared,
                    graph_paths(),
                    Some(links),
                    encoding,
                    output,
                );
            }
            write_line(output, &proof)?;
        }
        write_line(output, &CycleRow { record: "cycles", graph })?;
    }
    write_line(
        output,
        &serde_json::json!({
            "record": "summary",
            "import_root": source_name(&request.root)?,
            "metadata_entries": metadata_entries,
            "files": candidates.len(),
            "lookups": lookup_count,
            "worker_starts": worker_starts,
            "metrics_preserved": true,
        }),
    )
}

#[test]
#[ignore = "requires original Python corpus, trusted worker, explicit caps, and fresh output"]
fn retained_python_corpus() -> io::Result<()> {
    let root = required_path("FDU_VERIFIED_SOURCE_ROOT")?;
    let destination = required_path("FDU_VERIFIED_SOURCE_OUTPUT")?;
    let format = env::var("FDU_RETAINED_PYTHON_FORMAT");
    let module_request = match format.as_deref() {
        Ok("import-modules") => Some(ModuleRequest::from_env(ModuleProjection::Bases)?),
        Ok("import-loads") => Some(ModuleRequest::from_env(ModuleProjection::Written)?),
        Ok("import-prerequisites") => {
            Some(ModuleRequest::from_env(ModuleProjection::Prerequisites)?)
        }
        Ok("import-cycles") => Some(ModuleRequest::from_env(ModuleProjection::Cycles)?),
        Ok("authored-base-targets") => {
            Some(ModuleRequest::from_env(ModuleProjection::AuthoredTargets)?)
        }
        Ok("authored-graph-jsonl") => Some(ModuleRequest::from_env(
            ModuleProjection::AuthoredGraph(GraphEncoding::JsonLines),
        )?),
        Ok("unlinked-authored-graph-jsonl") => {
            Some(ModuleRequest::from_env(ModuleProjection::UnlinkedGraph)?)
        }
        _ => None,
    };
    let (projection, producer) = match format.as_deref() {
        Ok("graph-jsonl") => (WorkerProjection::ClassGraph, GRAPH_PRODUCER),
        Ok("import-facts" | "import-modules") => {
            (WorkerProjection::ImportGraph, IMPORT_GRAPH_PRODUCER)
        }
        Ok(
            "import-dependencies"
            | "import-loads"
            | "import-prerequisites"
            | "import-cycles"
            | "authored-base-targets"
            | "authored-graph-jsonl"
            | "unlinked-authored-graph-jsonl",
        ) => (WorkerProjection::ImportDependencies, DEPENDENCY_PRODUCER),
        Ok("capture") | Err(env::VarError::NotPresent) => {
            (WorkerProjection::Declarations, PRODUCER)
        }
        _ => {
            return Err(io::Error::other(
                "expected capture, graph-jsonl, import-facts, import-modules, import-loads, import-prerequisites, import-cycles, authored-base-targets, authored-graph-jsonl, unlinked-authored-graph-jsonl, or import-dependencies",
            ));
        }
    };
    let limits = PythonAdmissionLimits {
        source_bytes: REQUEST_BYTES,
        declarations: MAX_FACTS,
        retained_bytes: positive_limit("FDU_RETAINED_PYTHON_BYTES")?,
        retained_files: positive_limit("FDU_RETAINED_PYTHON_FILES")?,
        retained_declarations: positive_limit("FDU_RETAINED_PYTHON_DECLARATIONS")?,
    };
    let Corpus { mut index, mut candidates } = scan_corpus(&root, &["py"])?;
    if let Some(request) = &module_request {
        candidates.retain(|(_, candidate)| candidate.relative_path.starts_with(&request.root));
        if candidates.is_empty() {
            return Err(io::Error::other("Python import root contains no selected source files"));
        }
    }
    let prepared = index.prepare_python_declarations(producer, limits);
    let mut worker = retained_worker_from("FDU_VERIFIED_PYTHON_PROBE", projection)?;
    let dependencies = matches!(projection, WorkerProjection::ImportDependencies);
    let imports = matches!(projection, WorkerProjection::ImportGraph) || dependencies;
    let mut bytes = 0_u64;
    // Finish the whole request before exporting any rows. Reading the store below
    // therefore proves that earlier files survived subsequent content commits.
    for (file, candidate) in &candidates {
        let (observation, read) =
            observe_retained_python(&index, candidate, &prepared, &mut worker);
        let metrics = observation.metrics.analysis.clone();
        let outcome = observation.apply(&mut index);
        if outcome != AnalysisApplyOutcome::Applied {
            return Err(io::Error::other(format!(
                "{file}: retained admission refused: {outcome:?}"
            )));
        }
        if index.content().and_then(|content| content.file(&candidate.relative_path))
            != Some(&metrics)
        {
            return Err(io::Error::other(format!("{file}: producer changed the metrics result")));
        }
        bytes = bytes.checked_add(read).ok_or_else(|| io::Error::other("read byte overflow"))?;
    }
    if worker.starts() != 1 {
        return Err(io::Error::other("corpus worker did not remain in one process"));
    }
    let (files, declarations, retained_bytes) = index
        .content()
        .and_then(ContentIndex::python_usage)
        .ok_or_else(|| io::Error::other("producer store disappeared"))?;
    if files != candidates.len() {
        return Err(io::Error::other("producer store lost a file"));
    }
    let mut temporary = capture_file(&destination)?;
    let mut output = BufWriter::new(temporary.as_file_mut());
    if let Some(request) = module_request {
        write_import_modules(
            &Arc::new(index),
            &prepared,
            &candidates,
            &request,
            worker.starts(),
            &mut output,
        )?;
    } else if matches!(projection, WorkerProjection::ClassGraph) {
        RetainedPythonReportJoin::new(index)?.write_class_graph(&prepared, &mut output)?;
    } else {
        let mut join = RetainedPythonReportJoin::new(index)?;
        for (file, candidate) in &candidates {
            let file_key = join.take_file_key(&candidate.relative_path)?;
            let content =
                join.index().content().ok_or_else(|| io::Error::other("content disappeared"))?;
            let retained =
                content.python_file(&candidate.relative_path, &prepared).map_err(|reason| {
                    io::Error::other(format!("{file}: no retained result: {reason:?}"))
                })?;
            let source = std::str::from_utf8(retained.source()).map_err(io::Error::other)?;
            let (class_bases, import_facts) = if imports {
                let bases = retained
                    .class_bases()
                    .ok_or_else(|| io::Error::other("retained class bases missing"))?;
                let facts = retained
                    .import_facts()
                    .ok_or_else(|| io::Error::other("retained import facts missing"))?;
                (Some(bases), Some(facts))
            } else {
                (None, None)
            };
            let rows = retained
                .declarations()
                .iter()
                .map(|row| {
                    let kind = match row.kind {
                        PythonDeclarationKind::Class => "class",
                        PythonDeclarationKind::Function => "function",
                        PythonDeclarationKind::AsyncFunction => "async_function",
                    };
                    // Admission checked these UTF-8 boundaries against this exact source.
                    let name = &source[row.name_start as usize..row.name_end as usize];
                    (
                        kind,
                        name,
                        row.owner,
                        row.start,
                        row.end,
                        row.name_start,
                        row.name_end,
                        row.header_end,
                    )
                })
                .collect();
            write_line(
                &mut output,
                &CaptureRecord {
                    record: "source",
                    file,
                    file_key: &file_key,
                    status: "committed",
                    bytes: source.len(),
                    source,
                    declarations: rows,
                    class_bases,
                    import_facts,
                },
            )?;
        }
        join.finish()?;
        let mut summary = serde_json::json!({
            "record": "summary", "files": files, "bytes": bytes,
            "declarations": declarations, "retained_bytes": retained_bytes,
            "row_bytes": std::mem::size_of::<PythonDeclaration>(),
            "worker_starts": worker.starts(), "metrics_preserved": true,
            "producer": producer.analyzer.0, "version": producer.version.0,
            "options": producer.options.0,
            "limits": {"source_bytes": limits.source_bytes,
                "declarations": limits.declarations, "retained_bytes": limits.retained_bytes,
                "retained_files": limits.retained_files, "retained_declarations": limits.retained_declarations},
        });
        if imports {
            summary["relationship_row_bytes"] = serde_json::json!({
                "class_base": std::mem::size_of::<PythonClassBase>(),
                "class_export": std::mem::size_of::<(Box<str>, u32)>(),
                "import_base": std::mem::size_of::<PythonImportBase>(),
            });
        }
        if dependencies {
            summary["dependency_row_bytes"] = serde_json::json!({
                "statement": std::mem::size_of::<PythonDependency>(),
                "alias": std::mem::size_of::<DependencyAlias>(),
            });
        }
        write_line(&mut output, &summary)?;
    }
    output.flush()?;
    drop(output);
    persist_capture(temporary, &destination)
}

fn capture_file(destination: &Path) -> io::Result<tempfile::NamedTempFile> {
    let parent = destination.parent().filter(|path| !path.as_os_str().is_empty());
    tempfile::NamedTempFile::new_in(parent.unwrap_or_else(|| Path::new(".")))
}

fn persist_capture(temporary: tempfile::NamedTempFile, destination: &Path) -> io::Result<()> {
    temporary.as_file().sync_all()?;
    temporary.persist_noclobber(destination)?;
    Ok(())
}

#[test]
#[ignore = "requires the pinned Python parser worker and a fresh output path"]
fn retained_python_graph_revisions() -> io::Result<()> {
    graph_revisions::check()
}
