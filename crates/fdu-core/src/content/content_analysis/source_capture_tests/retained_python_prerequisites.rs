//! Source-module identity and prerequisite roles over one immutable capture.

use std::io;
use std::path::Path;

use serde::Serialize;

use crate::content::content_python_declarations::python_name_component;
use crate::report_format::shared_capture_probe::RetainedPythonReportJoin;

use super::retained_python_module_cycles::ModuleKey;
use super::retained_python_modules::{CapturedModuleRoot, ModuleChoice, ModuleOutcome};
use super::verified_source_replay::source_name;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum ModuleKind {
    Module,
    Package,
    Namespace,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum ImporterCoverage {
    Qualified,
    Unselected,
    UnsupportedName,
}

#[derive(Clone, Serialize)]
pub(super) struct ImporterIdentity {
    name: Option<String>,
    kind: ModuleKind,
    file_key: String,
    coverage: ImporterCoverage,
}

impl ImporterIdentity {
    pub(super) fn file_key(&self) -> &str {
        &self.file_key
    }

    pub(super) fn cycle_key(&self) -> Option<ModuleKey<'_>> {
        if self.coverage != ImporterCoverage::Qualified {
            return None;
        }
        Some(ModuleKey { name: self.name.as_deref()?, file_key: &self.file_key })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum SourceIdentity {
    Canonical,
    AlternateSource,
}

#[derive(Serialize)]
struct Destination<'a> {
    name: &'a str,
    path: &'a str,
    kind: ModuleKind,
    file_key: Option<String>,
    identity: SourceIdentity,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum PrerequisiteRole {
    AlreadyIntroducedAncestor,
    Prerequisite,
}

#[derive(Serialize)]
struct Prerequisite<'a> {
    name: String,
    path: &'a str,
    file_key: String,
    role: PrerequisiteRole,
}

#[derive(Default, Serialize)]
pub(super) struct ModulePrerequisites<'a> {
    destination: Option<Destination<'a>>,
    ordered_prerequisites: Vec<Prerequisite<'a>>,
}

impl ModulePrerequisites<'_> {
    pub(super) fn cycle_destination(&self) -> Option<ModuleKey<'_>> {
        let destination = self.destination.as_ref()?;
        Some(ModuleKey { name: destination.name, file_key: destination.file_key.as_deref()? })
    }

    pub(super) fn cycle_initializers(&self) -> impl Iterator<Item = ModuleKey<'_>> {
        self.ordered_prerequisites
            .iter()
            .filter(|row| row.role == PrerequisiteRole::Prerequisite)
            .map(|row| ModuleKey { name: &row.name, file_key: &row.file_key })
    }
}

fn module_spelling(path: &str) -> Option<(String, ModuleKind)> {
    // Within the explicit import root, a top-level __init__.py is an ordinary file.
    if let Some(directory) = path.strip_suffix("/__init__.py") {
        return Some((directory.replace('/', "."), ModuleKind::Package));
    }
    path.strip_suffix(".py").map(|stem| (stem.replace('/', "."), ModuleKind::Module))
}

pub(super) fn importer_identity(
    resolver: &CapturedModuleRoot<'_>,
    report: &RetainedPythonReportJoin,
    root: &Path,
    file: &Path,
) -> io::Result<ImporterIdentity> {
    let relative = source_name(file.strip_prefix(root).map_err(io::Error::other)?)?;
    let (spelling, kind) = module_spelling(&relative)
        .ok_or_else(|| io::Error::other("captured importer is not a Python source file"))?;
    // Dots within physical names are not component separators. Synthesized names
    // use the same ASCII component restriction as the captured relative lookup.
    let valid = relative.strip_suffix(".py").is_some_and(|stem| {
        stem.split('/').all(|part| part.is_ascii() && python_name_component(part))
    });
    let (name, coverage) = if valid {
        let choice = resolver.resolve(file, 0, Some(&spelling))?;
        let coverage = if choice.outcome == ModuleOutcome::Source
            && choice.target.as_deref() == Some(relative.as_str())
        {
            ImporterCoverage::Qualified
        } else {
            ImporterCoverage::Unselected
        };
        (Some(spelling), coverage)
    } else {
        (None, ImporterCoverage::UnsupportedName)
    };
    Ok(ImporterIdentity { name, kind, file_key: report.verify_file_key(file)?, coverage })
}

fn prerequisite_role(importer: &ImporterIdentity, name: &str) -> PrerequisiteRole {
    let already_introduced = importer.coverage == ImporterCoverage::Qualified
        && importer.name.as_deref().is_some_and(|module| {
            (module == name && importer.kind == ModuleKind::Package)
                || module.strip_prefix(name).is_some_and(|suffix| suffix.starts_with('.'))
        });
    if already_introduced {
        PrerequisiteRole::AlreadyIntroducedAncestor
    } else {
        PrerequisiteRole::Prerequisite
    }
}

fn destination<'a>(
    choice: &'a ModuleChoice,
    report: &RetainedPythonReportJoin,
    root: &Path,
) -> io::Result<Option<Destination<'a>>> {
    if !matches!(choice.outcome, ModuleOutcome::Source | ModuleOutcome::Namespace) {
        return Ok(None);
    }
    let (name, path) = choice
        .module
        .as_deref()
        .zip(choice.target.as_deref())
        .ok_or_else(|| io::Error::other("successful Python lookup has no module or target"))?;
    if choice.outcome == ModuleOutcome::Namespace {
        return Ok(Some(Destination {
            name,
            path,
            kind: ModuleKind::Namespace,
            file_key: None,
            identity: SourceIdentity::Canonical,
        }));
    }
    let (canonical, kind) = module_spelling(path)
        .ok_or_else(|| io::Error::other("selected Python module is not a source file"))?;
    let (kind, identity) = if canonical == name {
        (kind, SourceIdentity::Canonical)
    } else {
        // The same source, explicitly loaded under pkg.__init__, is a module.
        (ModuleKind::Module, SourceIdentity::AlternateSource)
    };
    Ok(Some(Destination {
        name,
        path,
        kind,
        file_key: Some(report.verify_file_key(&root.join(path))?),
        identity,
    }))
}

pub(super) fn qualify_prerequisites<'a>(
    choice: Option<&'a ModuleChoice>,
    importer: &ImporterIdentity,
    report: &RetainedPythonReportJoin,
    root: &Path,
) -> io::Result<ModulePrerequisites<'a>> {
    let Some(choice) = choice else {
        return Ok(ModulePrerequisites::default());
    };
    let destination = destination(choice, report, root)?;
    let ordered_prerequisites = choice
        .initializers
        .iter()
        .map(|path| {
            let (name, _) = module_spelling(path)
                .filter(|(_, kind)| *kind == ModuleKind::Package)
                .ok_or_else(|| io::Error::other("initializer is not nested in a source package"))?;
            let role = prerequisite_role(importer, &name);
            let file_key = report.verify_file_key(&root.join(path))?;
            Ok(Prerequisite { name, path, file_key, role })
        })
        .collect::<io::Result<_>>()?;
    Ok(ModulePrerequisites { destination, ordered_prerequisites })
}

#[cfg(test)]
mod tests {
    use std::fs;

    use crate::scan::{ScanConfig, scan_into_index};

    use super::*;

    fn fixture() -> (tempfile::TempDir, RetainedPythonReportJoin) {
        let fixture = tempfile::tempdir().expect("temporary capture");
        for name in [
            "src/__init__.py",
            "src/reader.py",
            "src/pkg.py",
            "src/pkg/__init__.py",
            "src/pkg/sub/leaf.py",
            "src/with.dot.py",
            "src/café.py",
            "src/data/notes.txt",
            "src/sibling/__init__.py",
        ] {
            let path = fixture.path().join(name);
            fs::create_dir_all(path.parent().expect("parent directory")).expect("parents");
            fs::write(path, "# fixture\n").expect("captured bytes");
        }
        let config = ScanConfig { read_controls: false, ..ScanConfig::default() };
        let (index, scan) = scan_into_index(fixture.path(), &config).expect("scan");
        assert!(scan.is_complete());
        (fixture, RetainedPythonReportJoin::new(index).expect("report join"))
    }

    #[test]
    fn joins_source_keys_through_the_index_entry_path() {
        let (_fixture, report) = fixture();
        let authored = Path::new("src/pkg/__init__.py");
        let native = ["src", "pkg", "__init__.py"].iter().collect::<std::path::PathBuf>();
        assert_eq!(
            report.verify_file_key(authored).expect("source path spelling"),
            report.verify_file_key(&native).expect("native path spelling")
        );
        assert!(report.verify_file_key(Path::new("src/pkg")).is_err());
        assert!(report.verify_file_key(Path::new("src/missing.py")).is_err());
    }

    #[test]
    fn checks_canonical_importer_selection_without_discarding_source_keys() {
        let (fixture, report) = fixture();
        let root = Path::new("src");
        let resolver = CapturedModuleRoot::new(report.index(), root, 64).expect("root");
        // Filesystems can return a decomposed spelling for this path.
        let native_name = std::fs::read_dir(fixture.path().join(root))
            .expect("source directory")
            .map(|entry| entry.expect("source entry").file_name())
            .find(|name| name.to_string_lossy().starts_with("caf"))
            .expect("Unicode source name");
        let unicode_file = root.join(native_name);
        for (file, name, kind, coverage) in [
            (
                Path::new("src/__init__.py"),
                Some("__init__"),
                ModuleKind::Module,
                ImporterCoverage::Qualified,
            ),
            (
                Path::new("src/pkg/__init__.py"),
                Some("pkg"),
                ModuleKind::Package,
                ImporterCoverage::Qualified,
            ),
            (
                Path::new("src/pkg.py"),
                Some("pkg"),
                ModuleKind::Module,
                ImporterCoverage::Unselected,
            ),
            (
                Path::new("src/with.dot.py"),
                None,
                ModuleKind::Module,
                ImporterCoverage::UnsupportedName,
            ),
            (unicode_file.as_path(), None, ModuleKind::Module, ImporterCoverage::UnsupportedName),
        ] {
            let importer = importer_identity(&resolver, &report, root, file).expect("source");
            assert_eq!(importer.name.as_deref(), name);
            assert_eq!(importer.kind, kind);
            assert_eq!(importer.coverage, coverage);
            assert_eq!(importer.file_key, report.verify_file_key(file).expect("report row"));
        }
    }

    #[test]
    fn preserves_explicit_package_destinations_and_role_of_implicit_ancestors() {
        let (_fixture, report) = fixture();
        let root = Path::new("src");
        let resolver = CapturedModuleRoot::new(report.index(), root, 64).expect("root");
        let leaf = Path::new("src/pkg/sub/leaf.py");
        let importer = importer_identity(&resolver, &report, root, leaf).expect("source");

        let package = resolver.resolve(leaf, 0, Some("pkg")).expect("package choice");
        let regular = qualify_prerequisites(Some(&package), &importer, &report, root)
            .expect("package prerequisite");
        assert_eq!(
            regular.ordered_prerequisites[0].role,
            PrerequisiteRole::AlreadyIntroducedAncestor
        );
        let regular = regular.destination.expect("explicit package destination survives");
        assert_eq!((regular.name, regular.kind), ("pkg", ModuleKind::Package));

        let alias = resolver.resolve(leaf, 0, Some("pkg.__init__")).expect("alias choice");
        let alternate = qualify_prerequisites(Some(&alias), &importer, &report, root)
            .expect("alternate module prerequisite")
            .destination
            .expect("alias destination");
        assert_eq!(alternate.file_key, regular.file_key);
        assert_eq!(alternate.path, regular.path);
        assert_eq!((alternate.name, alternate.kind), ("pkg.__init__", ModuleKind::Module));
        assert_eq!(alternate.identity, SourceIdentity::AlternateSource);

        let current_package = Path::new("src/pkg/__init__.py");
        let package_importer =
            importer_identity(&resolver, &report, root, current_package).expect("package importer");
        let self_load = qualify_prerequisites(Some(&package), &package_importer, &report, root)
            .expect("explicit self load");
        assert_eq!(self_load.destination.expect("self destination").name, "pkg");
        assert_eq!(
            self_load.ordered_prerequisites[0].role,
            PrerequisiteRole::AlreadyIntroducedAncestor
        );
    }

    #[test]
    fn keeps_prerequisites_before_failed_terminals_and_namespace_without_a_key() {
        let (_fixture, report) = fixture();
        let root = Path::new("src");
        let resolver = CapturedModuleRoot::new(report.index(), root, 64).expect("root");
        let reader = Path::new("src/reader.py");
        let importer = importer_identity(&resolver, &report, root, reader).expect("source");
        let missing =
            resolver.resolve(reader, 0, Some("pkg.sub.missing")).expect("failed terminal");
        assert_eq!(missing.outcome, ModuleOutcome::MissingLocal);
        let failed = qualify_prerequisites(Some(&missing), &importer, &report, root)
            .expect("partial load trace");
        assert!(failed.destination.is_none());
        assert_eq!(failed.ordered_prerequisites.len(), 1);
        assert_eq!(failed.ordered_prerequisites[0].role, PrerequisiteRole::Prerequisite);
        assert_eq!(failed.ordered_prerequisites[0].name, "pkg");

        let directory = resolver.resolve(reader, 0, Some("data")).expect("namespace");
        let found = qualify_prerequisites(Some(&directory), &importer, &report, root)
            .expect("qualified trace")
            .destination
            .expect("namespace destination");
        assert_eq!((found.name, found.kind), ("data", ModuleKind::Namespace));
        assert!(found.file_key.is_none());
    }
}
