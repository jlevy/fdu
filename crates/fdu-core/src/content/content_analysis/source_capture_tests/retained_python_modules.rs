//! Source-only module choice over one complete, immutable retained import root.

use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::content::content_python_declarations::python_name_component;
use crate::{EntryId, EntryKind, Freshness, Index};

use super::verified_source_replay::source_name;

pub(super) struct CapturedModuleRoot<'a> {
    index: &'a Index,
    root: &'a Path,
    entries: Vec<EntryId>,
    compiled_by_directory: BTreeMap<EntryId, BTreeSet<String>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum ModuleOutcome {
    Source,
    Namespace,
    External,
    MissingLocal,
    NotPackage,
    Unsupported,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub(super) struct ModuleChoice {
    pub module: Option<String>,
    pub target: Option<String>,
    pub outcome: ModuleOutcome,
    /// Source package initializers encountered in root-to-leaf order.
    pub initializers: Vec<String>,
}

impl ModuleChoice {
    pub(super) fn represents_package(&self) -> bool {
        self.outcome == ModuleOutcome::Namespace
            || (self.outcome == ModuleOutcome::Source
                && self.module.as_deref().zip(self.target.as_deref()).is_some_and(
                    |(module, target)| {
                        target
                            .strip_suffix("/__init__.py")
                            .is_some_and(|directory| directory.split('/').eq(module.split('.')))
                    },
                ))
    }
}

#[derive(Serialize)]
pub(super) struct ModuleMetadata {
    record: &'static str,
    path: String,
    kind: &'static str,
}

pub(super) fn parse_import_root(text: &str) -> io::Result<PathBuf> {
    // The private runner uses captured UTF-8 POSIX paths on every platform.
    // Reject alternate spellings and traversal before handing a path to Index.
    if text.split('/').any(|part| {
        part.is_empty() || matches!(part, "." | "..") || part.contains(['\\', ':', '\0'])
    }) {
        return Err(io::Error::other("expected one normalized relative Python import root"));
    }
    Ok(text.split('/').collect())
}

impl<'a> CapturedModuleRoot<'a> {
    pub(super) fn new(
        index: &'a Index,
        root: &'a Path,
        metadata_entries: usize,
    ) -> io::Result<Self> {
        let scope = index.scope();
        if scope.max_depth.is_some()
            || scope.follow_symlinks
            || scope.one_filesystem
            || scope.hidden_fingerprint != 0
            || scope.exclude_special
            || scope.population != crate::query::IgnoredEntries::Include
            || index.freshness_at(root) != Freshness::Fresh
        {
            return Err(io::Error::other("Python import root needs a complete fresh capture"));
        }
        if metadata_entries == 0 || index.kind(root) != Some(EntryKind::Dir) {
            return Err(io::Error::other("Python import root must name a captured directory"));
        }
        let root_id = index.lookup(root).expect("captured directory");
        let mut entries = Vec::new();
        let mut pending = vec![root_id];
        let mut remaining = metadata_entries - 1;
        let mut compiled_by_directory = BTreeMap::new();
        while let Some(id) = pending.pop() {
            entries.push(id);
            if index.kind_of(id) != Some(EntryKind::Dir) {
                continue;
            }
            if index.directory_complete_of(id) != Some(true) {
                return Err(io::Error::other(
                    "Python import root contains an incomplete directory",
                ));
            }
            let children = index.children_of(id).expect("captured children");
            remaining = remaining.checked_sub(children.len()).ok_or_else(|| {
                io::Error::other("Python import root exceeds metadata entry limit")
            })?;
            for (name, child) in children.rev() {
                pending.push(child);
                // A directory named e.g. library.so is ordinary data. Only a
                // loader file (including an unsupported symlink) can shadow.
                if index.kind_of(child) != Some(EntryKind::Dir)
                    && let Some(stem) = name.to_str().and_then(compiled_stem)
                {
                    compiled_by_directory
                        .entry(id)
                        .or_insert_with(BTreeSet::new)
                        .insert(stem.into());
                }
            }
        }
        Ok(Self { index, root, entries, compiled_by_directory })
    }

    pub(super) fn metadata(
        &self,
    ) -> impl ExactSizeIterator<Item = io::Result<ModuleMetadata>> + '_ {
        self.entries.iter().map(|&id| {
            let path = self.index.path_of(id).expect("captured entry");
            let relative = path.strip_prefix(self.root).expect("entry below capture root");
            let kind = match self.index.kind_of(id).expect("captured kind") {
                EntryKind::Dir => "directory",
                EntryKind::File => "file",
                EntryKind::Symlink => "symlink",
                EntryKind::Other => "other",
            };
            Ok(ModuleMetadata { record: "metadata", path: source_name(relative)?, kind })
        })
    }

    pub(super) fn resolve(
        &self,
        importer: &Path,
        level: u32,
        requested: Option<&str>,
    ) -> io::Result<ModuleChoice> {
        let importer = importer
            .strip_prefix(self.root)
            .map_err(|_| io::Error::other("Python importer is outside the captured import root"))?;
        let Some(module) = absolute_module(importer, level, requested) else {
            return Ok(ModuleChoice {
                module: None,
                target: None,
                outcome: ModuleOutcome::Unsupported,
                initializers: Vec::new(),
            });
        };
        let mut initializers = Vec::new();
        let (outcome, target) = self.lookup(&module, &mut initializers)?;
        Ok(ModuleChoice { module: Some(module), target, outcome, initializers })
    }

    fn lookup(
        &self,
        module: &str,
        initializers: &mut Vec<String>,
    ) -> io::Result<(ModuleOutcome, Option<String>)> {
        use ModuleOutcome::{External, MissingLocal, Namespace, NotPackage, Source, Unsupported};

        let mut path = self.root.to_owned();
        let mut parts = module.split('.').peekable();
        let mut top = true;
        while let Some(component) = parts.next() {
            let parent = self.index.lookup(&path).expect("captured package directory");
            let directory = path.join(component);
            match self.index.kind(&directory) {
                Some(EntryKind::Symlink) => return Ok((Unsupported, None)),
                Some(EntryKind::Dir) => {
                    let id = self.index.lookup(&directory).expect("captured package");
                    match self.source_kind(&directory, id, "__init__") {
                        FileChoice::Source(initializer) => {
                            let initializer = self.target(&initializer)?;
                            if parts.peek().is_none() {
                                initializers.push(initializer.clone());
                                return Ok((Source, Some(initializer)));
                            }
                            initializers.push(initializer);
                            path = directory;
                            top = false;
                            continue;
                        }
                        FileChoice::Unsupported => return Ok((Unsupported, None)),
                        FileChoice::Absent => {}
                    }
                }
                _ => {}
            }
            match self.source_kind(&path, parent, component) {
                FileChoice::Source(source) => {
                    return if parts.peek().is_some() {
                        Ok((NotPackage, None))
                    } else {
                        Ok((Source, Some(self.target(&source)?)))
                    };
                }
                FileChoice::Unsupported => return Ok((Unsupported, None)),
                FileChoice::Absent => {}
            }
            if self.index.kind(&directory) != Some(EntryKind::Dir) {
                return Ok((if top { External } else { MissingLocal }, None));
            }
            if parts.peek().is_none() {
                return Ok((Namespace, Some(self.target(&directory)?)));
            }
            path = directory;
            top = false;
        }
        unreachable!("validated dotted name has at least one component")
    }

    fn source_kind(&self, directory: &Path, id: EntryId, stem: &str) -> FileChoice {
        if self.compiled_by_directory.get(&id).is_some_and(|names| names.contains(stem)) {
            return FileChoice::Unsupported;
        }
        let path = directory.join(format!("{stem}.py"));
        match self.index.kind(&path) {
            Some(EntryKind::File) => FileChoice::Source(path),
            Some(EntryKind::Symlink | EntryKind::Other) => FileChoice::Unsupported,
            Some(EntryKind::Dir) | None => FileChoice::Absent,
        }
    }

    fn target(&self, path: &Path) -> io::Result<String> {
        source_name(path.strip_prefix(self.root).expect("target in captured import root"))
    }
}

enum FileChoice {
    Source(PathBuf),
    Unsupported,
    Absent,
}

fn absolute_module(importer: &Path, level: u32, requested: Option<&str>) -> Option<String> {
    let mut components = Vec::new();
    if level > 0 {
        let package = importer.parent()?;
        let mut package = package.iter();
        let keep = package.clone().count().checked_sub(usize::try_from(level).ok()? - 1)?;
        // A top-level file has no package. A relative import cannot name the import root
        // itself, also when it supplies an explicit module argument.
        if keep == 0 {
            return None;
        }
        for part in package.by_ref().take(keep) {
            let part = part.to_str()?;
            // Synthesized package components come from directory names, which have
            // not passed a Python parser. This slice qualifies ASCII packages.
            if !part.is_ascii() || !python_name_component(part) {
                return None;
            }
            components.push(part);
        }
    }
    if let Some(module) = requested {
        components.extend(module.split('.'));
    }
    if components.is_empty() || !components.iter().all(|part| python_name_component(part)) {
        return None;
    }
    Some(components.join("."))
}

fn compiled_stem(name: &str) -> Option<&str> {
    let (stem, _) = name.split_once('.')?;
    (!stem.is_empty() && [".so", ".pyd", ".pyc"].iter().any(|suffix| name.ends_with(suffix)))
        .then_some(stem)
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::scan::{ScanConfig, scan_into_index};

    fn fixture() -> (tempfile::TempDir, Index) {
        let fixture = tempfile::tempdir().expect("fixture root");
        for path in [
            "src/use.py",
            "src/pkg.py",
            "src/pkg.so",
            "src/pkg/__init__.py",
            "src/pkg/nested/caller.py",
            "src/pkg/nested/deep/__init__.py",
            "src/pkg/local.py",
            "src/pkg/regular/__init__.py",
            "src/pkg/regular/child.py",
            "src/pkg/regular/blocked.so",
            "src/data/notes.txt",
            "src/file_wins/notes.txt",
            "src/file_wins.py",
            "src/native.py",
            "src/native.cpython-312.so",
            "src/c_only.pyc",
            "src/shadow.py",
            "src/shadow/__init__.abi3.so",
        ] {
            let file = fixture.path().join(path);
            fs::create_dir_all(file.parent().expect("fixture directory")).expect("fixture parents");
            fs::write(file, "pass\n").expect("fixture file");
        }
        #[cfg(unix)]
        std::os::unix::fs::symlink("missing.py", fixture.path().join("src/symbolic.py"))
            .expect("dangling fixture symlink");
        let config = ScanConfig { read_controls: false, ..ScanConfig::default() };
        let (index, scan) = scan_into_index(fixture.path(), &config).expect("fixture scan");
        assert!(scan.is_complete());
        (fixture, index)
    }

    #[test]
    fn complete_metadata_preserves_package_precedence_and_non_python_namespaces() {
        use ModuleOutcome::{External, MissingLocal, Namespace, NotPackage, Source, Unsupported};

        let (_fixture, index) = fixture();
        let resolver =
            CapturedModuleRoot::new(&index, Path::new("src"), 128).expect("captured root");
        for (module, outcome, target) in [
            ("pkg", Source, Some("pkg/__init__.py")),
            ("pkg.local", Source, Some("pkg/local.py")),
            ("pkg.unknown", MissingLocal, None),
            ("data", Namespace, Some("data")),
            ("data.unknown", MissingLocal, None),
            ("file_wins", Source, Some("file_wins.py")),
            ("file_wins.child", NotPackage, None),
            ("native", Unsupported, None),
            ("c_only", Unsupported, None),
            ("shadow", Unsupported, None),
            ("unknown", External, None),
        ] {
            let found = resolver.resolve(Path::new("src/use.py"), 0, Some(module)).expect("lookup");
            assert_eq!(
                found,
                ModuleChoice {
                    outcome,
                    module: Some(module.into()),
                    target: target.map(str::to_owned),
                    initializers: if module == "pkg" || module.starts_with("pkg.") {
                        vec!["pkg/__init__.py".into()]
                    } else {
                        Vec::new()
                    },
                }
            );
        }
        #[cfg(unix)]
        assert_eq!(
            resolver.resolve(Path::new("src/use.py"), 0, Some("symbolic")).expect("symlink result"),
            ModuleChoice {
                outcome: Unsupported,
                module: Some("symbolic".into()),
                target: None,
                initializers: Vec::new(),
            }
        );
        assert!(resolver.metadata().any(|row| {
            row.is_ok_and(|row| row.path == "data/notes.txt" && row.kind == "file")
        }));
    }

    #[test]
    fn traces_package_initializers_before_the_terminal_outcome() {
        use ModuleOutcome::{MissingLocal, Source, Unsupported};

        let (_fixture, index) = fixture();
        let resolver =
            CapturedModuleRoot::new(&index, Path::new("src"), 128).expect("captured root");
        for (module, outcome, target) in [
            ("pkg.regular", Source, Some("pkg/regular/__init__.py")),
            ("pkg.regular.child", Source, Some("pkg/regular/child.py")),
            ("pkg.regular.missing", MissingLocal, None),
            ("pkg.regular.blocked", Unsupported, None),
        ] {
            let choice =
                resolver.resolve(Path::new("src/use.py"), 0, Some(module)).expect("lookup");
            assert_eq!(choice.outcome, outcome);
            assert_eq!(choice.target.as_deref(), target);
            assert_eq!(choice.initializers, ["pkg/__init__.py", "pkg/regular/__init__.py"]);
        }
        let across_namespace = resolver
            .resolve(Path::new("src/use.py"), 0, Some("pkg.nested.deep"))
            .expect("nested regular package");
        assert_eq!(across_namespace.outcome, Source);
        assert_eq!(across_namespace.target.as_deref(), Some("pkg/nested/deep/__init__.py"));
        assert_eq!(
            across_namespace.initializers,
            ["pkg/__init__.py", "pkg/nested/deep/__init__.py"],
        );
    }

    #[test]
    fn package_member_lookup_distinguishes_the_initializer_as_a_plain_module() {
        let (_fixture, index) = fixture();
        let resolver =
            CapturedModuleRoot::new(&index, Path::new("src"), 128).expect("captured root");
        for (name, expected) in [("pkg", true), ("pkg.nested", true), ("pkg.__init__", false)] {
            let choice = resolver.resolve(Path::new("src/use.py"), 0, Some(name)).expect("lookup");
            assert_eq!(choice.represents_package(), expected, "{name}");
        }
    }

    #[test]
    fn relative_imports_are_based_on_the_captured_package() {
        let (_fixture, index) = fixture();
        let resolver =
            CapturedModuleRoot::new(&index, Path::new("src"), 128).expect("captured root");
        let caller = Path::new("src/pkg/nested/caller.py");
        assert_eq!(
            resolver.resolve(caller, 2, Some("local")).expect("parent import"),
            ModuleChoice {
                outcome: ModuleOutcome::Source,
                module: Some("pkg.local".into()),
                target: Some("pkg/local.py".into()),
                initializers: vec!["pkg/__init__.py".into()],
            }
        );
        assert_eq!(
            resolver.resolve(caller, 1, None).expect("current package"),
            ModuleChoice {
                outcome: ModuleOutcome::Namespace,
                module: Some("pkg.nested".into()),
                target: Some("pkg/nested".into()),
                initializers: vec!["pkg/__init__.py".into()],
            }
        );
        assert_eq!(absolute_module(Path::new("🦀/use.py"), 1, Some("target")), None);
        assert_eq!(absolute_module(Path::new("café/use.py"), 1, Some("target")), None);
        assert_eq!(absolute_module(Path::new("use.py"), 0, Some("café")), Some("café".into()));
        for (importer, level) in [(caller, 3), (Path::new("src/use.py"), 1)] {
            let found = resolver.resolve(importer, level, Some("local")).expect("explicit refusal");
            assert_eq!(
                found,
                ModuleChoice {
                    outcome: ModuleOutcome::Unsupported,
                    module: None,
                    target: None,
                    initializers: Vec::new(),
                }
            );
        }
        assert!(resolver.resolve(Path::new("other.py"), 0, Some("pkg")).is_err());
    }

    #[test]
    fn rejects_narrowed_roots_unavailable_directories_and_metadata_caps() {
        for root in ["", ".", "src/../src", "/src", "src//pkg", "src/", "src\\pkg", "C:/src"] {
            assert!(parse_import_root(root).is_err(), "{root}");
        }
        assert_eq!(parse_import_root("src/pkg").expect("ordinary root"), Path::new("src/pkg"));
        let (fixture, index) = fixture();
        assert!(CapturedModuleRoot::new(&index, Path::new("missing"), 128).is_err());
        assert!(CapturedModuleRoot::new(&index, Path::new("src"), 1).is_err());
        let config =
            ScanConfig { max_depth: Some(2), read_controls: false, ..ScanConfig::default() };
        let (narrowed, _) = scan_into_index(fixture.path(), &config).expect("narrowed fixture");
        assert!(CapturedModuleRoot::new(&narrowed, Path::new("src"), 128).is_err());
    }
}
