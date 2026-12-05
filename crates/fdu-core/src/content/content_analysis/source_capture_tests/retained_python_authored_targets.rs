//! Join qualified, directly written base imports to authored class declarations.

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::content::AnalysisCandidate;
use crate::content::content_python_declarations::{
    DependencyKind, ImportBaseBinding, PythonClassBase, PythonDependency, PythonImportBase,
    PythonImportFacts, PythonPreparation,
};
use crate::report_format::shared_capture_probe::{
    AuthoredBaseLink, AuthoredBaseLinks, AuthoredBaseResolution, CapturedAuthoredBaseLinks,
    RetainedPythonReportJoin,
};

use super::retained_python_module_cycles::CycleGraph;
use super::retained_python_modules::{CapturedModuleRoot, ModuleChoice, ModuleOutcome};
use super::retained_python_prerequisites::{ImporterIdentity, importer_identity};

#[derive(Serialize)]
pub(super) struct AuthoredBaseTargets<'a> {
    #[serde(skip)]
    report: &'a RetainedPythonReportJoin,
    record: &'static str,
    semantics: &'static str,
    runtime_availability: &'static str,
    files: Vec<FileTargets<'a>>,
}

impl AuthoredBaseTargets<'_> {
    pub(super) fn into_graph_links(self) -> io::Result<CapturedAuthoredBaseLinks> {
        let mut links = AuthoredBaseLinks::new();
        for file in self.files {
            for base in file.bases {
                let BaseRow::Checked(base) = base else { continue };
                let CheckedBase { class_start, base_ordinal, span, outcome, target, .. } = *base;
                let resolution = match (outcome, target) {
                    (Outcome::Target(TargetOutcome::Linked), Some(target)) => {
                        AuthoredBaseResolution::Target {
                            file_key: target.file_key,
                            class_start: target.class_start,
                        }
                    }
                    (failure, None) => {
                        AuthoredBaseResolution::Refused(failure.refusal().ok_or_else(|| {
                            io::Error::other("authored graph outcome lacks its checked target")
                        })?)
                    }
                    (_, Some(_)) => {
                        return Err(io::Error::other(
                            "refused authored graph outcome has a target",
                        ));
                    }
                };
                let row = AuthoredBaseLink { span, resolution };
                if links
                    .entry(file.importer.file_key().to_owned())
                    .or_default()
                    .insert((class_start, base_ordinal), row)
                    .is_some()
                {
                    return Err(io::Error::other("duplicate authored graph base"));
                }
            }
        }
        Ok(self.report.capture_authored_links(links))
    }
}

#[derive(Serialize)]
struct FileTargets<'a> {
    file: &'a str,
    importer: ImporterIdentity,
    classes: BTreeMap<&'a str, u32>,
    bases: Vec<BaseRow<'a>>,
}

struct RetainedSource<'a> {
    file: &'a str,
    importer: ImporterIdentity,
    class_bases: &'a [PythonClassBase],
    imports: &'a PythonImportFacts,
}

#[derive(Serialize)]
#[serde(untagged)]
enum BaseRow<'a> {
    Unresolved(&'a PythonImportBase),
    Checked(Box<CheckedBase<'a>>),
}

#[derive(Serialize)]
struct CheckedBase<'a> {
    class_start: u32,
    base_ordinal: u32,
    span: (u32, u32),
    #[serde(flatten)]
    witness: ImportWitness<'a>,
    outcome: Outcome,
    module_choice: ModuleChoice,
    target: Option<AuthoredClass>,
    cycle_context: Option<CycleContext>,
}

#[derive(Serialize)]
struct ImportWitness<'a> {
    binding: &'a str,
    member: &'a str,
    module: Option<&'a str>,
    level: u32,
    import_span: (u32, u32),
}

#[derive(Serialize)]
#[serde(untagged)]
enum Outcome {
    Module(ModuleOutcome),
    Target(TargetOutcome),
}

impl Outcome {
    fn refusal(self) -> Option<&'static str> {
        Some(match self {
            Self::Module(ModuleOutcome::Namespace) => "namespace",
            Self::Module(ModuleOutcome::External) => "external",
            Self::Module(ModuleOutcome::MissingLocal) => "missing_local",
            Self::Module(ModuleOutcome::NotPackage) => "not_package",
            Self::Module(ModuleOutcome::Unsupported) => "unsupported",
            Self::Target(TargetOutcome::UnqualifiedImporter) => "unqualified_importer",
            Self::Target(TargetOutcome::SelfImport) => "self_import",
            Self::Target(TargetOutcome::UnavailableSource) => "unavailable_source",
            Self::Target(TargetOutcome::UnqualifiedTargetIdentity) => "unqualified_target_identity",
            Self::Target(TargetOutcome::NoUniqueSourceClass) => "no_unique_source_class",
            Self::Module(ModuleOutcome::Source) | Self::Target(TargetOutcome::Linked) => {
                return None;
            }
        })
    }
}

#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
enum TargetOutcome {
    UnqualifiedImporter,
    SelfImport,
    UnavailableSource,
    UnqualifiedTargetIdentity,
    NoUniqueSourceClass,
    Linked,
}

#[derive(Serialize)]
struct AuthoredClass {
    module_name: String,
    file: String,
    file_key: String,
    class_start: u32,
}

#[derive(Serialize)]
struct CycleContext {
    source_vertex: usize,
    target_vertex: usize,
}

fn has_original_alias(
    dependencies: &[PythonDependency],
    base_start: u32,
    witness: &ImportWitness<'_>,
) -> bool {
    let (start, end) = witness.import_span;
    // Retained statements and their aliases are sorted and non-overlapping.
    let ordinal = dependencies.partition_point(|statement| statement.5 < end);
    let Some(statement) = dependencies.get(ordinal) else {
        return false;
    };
    statement.0 == DependencyKind::FromImport
        && statement.1.as_deref() == witness.module
        && statement.2 == witness.level
        && statement.3.is_none()
        && statement.4 < start
        && statement.5 <= base_start
        && statement.6.iter().any(|(member, alias, begin, finish)| {
            (*begin, *finish) == (start, end)
                && member.as_ref() == witness.member
                && alias.as_deref().unwrap_or(member) == witness.binding
        })
}

struct TargetProjection<'capture, 'source, 'index> {
    resolver: &'capture CapturedModuleRoot<'index>,
    report: &'source RetainedPythonReportJoin,
    root: &'capture Path,
    graph: &'capture CycleGraph,
    sources: BTreeMap<PathBuf, RetainedSource<'source>>,
}

impl TargetProjection<'_, '_, '_> {
    fn link(&self, source: &RetainedSource<'_>, row: &mut CheckedBase<'_>) -> io::Result<()> {
        let Some(from) = source.importer.cycle_key() else {
            row.outcome = Outcome::Target(TargetOutcome::UnqualifiedImporter);
            return Ok(());
        };
        if row.module_choice.outcome != ModuleOutcome::Source {
            row.outcome = Outcome::Module(row.module_choice.outcome);
            return Ok(());
        }
        let (module_name, path) = row
            .module_choice
            .module
            .as_deref()
            .zip(row.module_choice.target.as_deref())
            .ok_or_else(|| io::Error::other("source module choice is missing its identity"))?;
        let target_path = self.root.join(path);
        let Some(target) = self.sources.get(&target_path) else {
            row.outcome = Outcome::Target(TargetOutcome::UnavailableSource);
            return Ok(());
        };
        if target.file == source.file {
            row.outcome = Outcome::Target(TargetOutcome::SelfImport);
            return Ok(());
        }
        let Some(to) = target.importer.cycle_key() else {
            row.outcome = Outcome::Target(TargetOutcome::UnqualifiedTargetIdentity);
            return Ok(());
        };
        let file_key = self.report.verify_file_key(&target_path)?;
        if to.name != module_name || to.file_key != file_key {
            row.outcome = Outcome::Target(TargetOutcome::UnqualifiedTargetIdentity);
            return Ok(());
        }
        let classes = &target.imports.classes;
        let Ok(ordinal) =
            classes.binary_search_by(|(name, _)| name.as_ref().cmp(row.witness.member))
        else {
            row.outcome = Outcome::Target(TargetOutcome::NoUniqueSourceClass);
            return Ok(());
        };
        let [source_vertex, target_vertex] =
            self.graph.primary_edge_indices(from, to).ok_or_else(|| {
                io::Error::other("authored base target lacks its direct graph witness")
            })?;
        row.outcome = Outcome::Target(TargetOutcome::Linked);
        row.target = Some(AuthoredClass {
            module_name: module_name.to_owned(),
            file: target.file.to_owned(),
            file_key,
            class_start: classes[ordinal].1,
        });
        row.cycle_context = Some(CycleContext { source_vertex, target_vertex });
        Ok(())
    }

    fn file<'source>(
        &self,
        file: &Path,
        source: &RetainedSource<'source>,
    ) -> io::Result<FileTargets<'source>> {
        let classes = source.imports.classes.iter().map(|(name, start)| (name.as_ref(), *start));
        let dependencies = source
            .imports
            .dependencies
            .as_deref()
            .ok_or_else(|| io::Error::other("authored base targets require written imports"))?;
        let mut bases = Vec::with_capacity(source.imports.bases.len());
        for (base, class_base) in source.imports.bases.iter().zip(source.class_bases) {
            let ImportBaseBinding::Import { binding, member, module, level, import_span } =
                &base.binding
            else {
                bases.push(BaseRow::Unresolved(base));
                continue;
            };
            let witness = ImportWitness {
                binding,
                member,
                module: module.as_deref(),
                level: *level,
                import_span: *import_span,
            };
            if !has_original_alias(dependencies, base.class_start, &witness) {
                return Err(io::Error::other(format!(
                    "{}: authored base lacks its original import alias",
                    source.file
                )));
            }
            let module_choice = self.resolver.resolve(file, witness.level, witness.module)?;
            let mut checked = CheckedBase {
                class_start: base.class_start,
                base_ordinal: base.base_ordinal,
                span: class_base.span,
                witness,
                outcome: Outcome::Module(module_choice.outcome),
                module_choice,
                target: None,
                cycle_context: None,
            };
            self.link(source, &mut checked)?;
            bases.push(BaseRow::Checked(Box::new(checked)));
        }
        Ok(FileTargets {
            file: source.file,
            importer: source.importer.clone(),
            classes: classes.collect(),
            bases,
        })
    }
}

pub(super) fn collect_authored_base_targets<'a>(
    resolver: &CapturedModuleRoot<'_>,
    report: &'a RetainedPythonReportJoin,
    root: &Path,
    graph: &CycleGraph,
    prepared: &PythonPreparation,
    candidates: &'a [(String, AnalysisCandidate)],
) -> io::Result<AuthoredBaseTargets<'a>> {
    let content =
        report.index().content().ok_or_else(|| io::Error::other("content disappeared"))?;
    let mut sources = BTreeMap::new();
    for (file, candidate) in candidates {
        let path = &candidate.relative_path;
        let retained = content.python_file(path, prepared).map_err(|reason| {
            io::Error::other(format!("{file}: no retained result: {reason:?}"))
        })?;
        let importer = importer_identity(resolver, report, root, path)?;
        let class_bases =
            retained.class_bases().ok_or_else(|| io::Error::other("class bases missing"))?;
        let imports =
            retained.import_facts().ok_or_else(|| io::Error::other("import facts missing"))?;
        sources.insert(path.clone(), RetainedSource { file, importer, class_bases, imports });
    }
    let projection = TargetProjection { resolver, report, root, graph, sources };
    let files = candidates
        .iter()
        .map(|(_, candidate)| {
            let path = &candidate.relative_path;
            projection.file(path, &projection.sources[path])
        })
        .collect::<io::Result<Vec<_>>>()?;
    Ok(AuthoredBaseTargets {
        report,
        record: "authored_base_targets",
        semantics: "authored_declaration",
        runtime_availability: "unassessed",
        files,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base_requires_the_matching_prior_from_import_alias() {
        let witness = ImportWitness {
            binding: "Local",
            member: "Base",
            module: Some("pkg"),
            level: 1,
            import_span: (17, 30),
        };
        let statement = |kind, module: &str, level, owner, name: &str, alias: &str| {
            PythonDependency(
                kind,
                Some(module.into()),
                level,
                owner,
                0,
                30,
                Box::new([(name.into(), Some(alias.into()), 17, 30)]),
            )
        };
        let row = statement(DependencyKind::FromImport, "pkg", 1, None, "Base", "Local");
        assert!(has_original_alias(&[row], 31, &witness));
        for other in [
            statement(DependencyKind::Import, "pkg", 1, None, "Base", "Local"),
            statement(DependencyKind::FromImport, "other", 1, None, "Base", "Local"),
            statement(DependencyKind::FromImport, "pkg", 0, None, "Base", "Local"),
            statement(DependencyKind::FromImport, "pkg", 1, Some(0), "Base", "Local"),
            statement(DependencyKind::FromImport, "pkg", 1, None, "Other", "Local"),
            statement(DependencyKind::FromImport, "pkg", 1, None, "Base", "Other"),
        ] {
            assert!(!has_original_alias(&[other], 31, &witness));
        }
        let row = statement(DependencyKind::FromImport, "pkg", 1, None, "Base", "Local");
        assert!(!has_original_alias(&[row], 29, &witness));
    }
}
