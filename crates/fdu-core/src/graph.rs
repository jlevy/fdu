//! Ordered file and directory identities over one immutable prepared capture.
//!
//! Keys identify paths within a root manifest. They do not establish that independently
//! prepared captures contain the same facts; the capture join token is a separate
//! identity. Metadata export borrows the same facts without reading source files.

mod graph_capture_token;
mod graph_export;
mod graph_structure_export;
pub(crate) mod graph_writer;

pub use graph_capture_token::CaptureToken;
pub use graph_structure_export::{GraphExportOptions, GraphExportReport, StructureCoverage};
pub use graph_writer::{
    GRAPH_SCHEMA, GRAPH_SCHEMA_V2, GraphEncoding, GraphSchemaVersion, GraphWriteStatus,
};

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::path_identity::{native_root_identity, push_tagged_os_identity};
use crate::query::{
    Candidate, CompiledFilter, DirectoryMetricBasis, Filter, FilterEvaluationMode, IgnoredEntries,
    NameIdentity, NamedRoot, SubtreeValues, measure_subtrees,
};
use crate::{Attrs, EntryId, EntryKind, Index, PreparedCapture, Times};

/// One root in a capture's canonical graph manifest.
#[derive(Debug)]
#[non_exhaustive]
pub struct InventoryRoot<'capture> {
    /// Manifest ordinal as `r0`, `r1`, and so on, independent of argument order.
    /// Adding or removing a root can change these ordinals.
    pub key: String,
    /// The root position carried by report rows (zero for a single-root report).
    pub report_position: usize,
    /// Caller label and validated canonical path; labels do not determine identity.
    pub named: &'capture NamedRoot,
    index: &'capture Index,
}

impl<'capture> InventoryRoot<'capture> {
    /// The immutable retained index shared with the capture's report reader.
    pub fn index(&self) -> &'capture Index {
        self.index
    }
}

/// A borrowed directory or regular file from the capture.
///
/// The path buffer is valid only during the visitor call. Copy values explicitly when
/// they must outlive that call; traversal does not retain a second inventory.
#[derive(Debug)]
#[non_exhaustive]
pub struct InventoryEntry<'visit> {
    /// The owning manifest root, including its report position.
    pub root: &'visit InventoryRoot<'visit>,
    /// The entry's handle in that root's retained index.
    pub id: EntryId,
    /// Always [`EntryKind::Dir`] or [`EntryKind::File`].
    pub kind: EntryKind,
    /// Exact native path relative to the root; the root's path is empty.
    pub path: &'visit Path,
    /// Captured inode attributes, unchanged by later filesystem mutations.
    pub attrs: &'visit Attrs,
}

/// A borrowed directory or regular file emitted during filtered graph traversal.
///
/// Ancestor directories needed solely for parent-chain integrity carry `selected == false`
/// and `structural_context == true`, while directly admitted directories and regular files
/// carry `selected == true` and `structural_context == false`.
#[derive(Debug)]
#[non_exhaustive]
pub struct FilteredInventoryEntry<'visit> {
    /// Underlying borrowed inventory entry.
    pub entry: InventoryEntry<'visit>,
    /// True when this entry itself satisfied every active filter predicate.
    pub selected: bool,
    /// True when this directory was emitted solely as an ancestor of a selected descendant.
    pub structural_context: bool,
}

/// One pending un-emitted ancestor directory held on the O(depth) traversal stack.
struct PendingAncestor<'a> {
    id: EntryId,
    path: PathBuf,
    attrs: &'a Attrs,
}
impl InventoryEntry<'_> {
    /// Lossless path key using the report's path encoding, without normalization.
    pub fn key(&self) -> String {
        path_key(&self.root.key, self.kind, self.path)
    }

    /// The owning directory's key; the root itself has no parent.
    pub fn parent_key(&self) -> Option<String> {
        self.path.parent().map(|parent| path_key(&self.root.key, EntryKind::Dir, parent))
    }
}

/// A graph inventory facade borrowing the same state as [`PreparedCapture::report`].
///
/// Construction retains only a manifest proportional to the number of roots, borrowing
/// their labels and indexes. It neither copies retained entries nor acquires live locks.
#[derive(Debug)]
pub struct GraphInventory<'capture> {
    roots: Vec<InventoryRoot<'capture>>,
}

impl<'capture> GraphInventory<'capture> {
    pub(crate) fn new(capture: &'capture PreparedCapture) -> Self {
        let mut roots: Vec<_> = capture
            .request()
            .roots()
            .into_iter()
            .zip(capture.indexes())
            .enumerate()
            .map(|(report_position, (named, index))| InventoryRoot {
                key: String::new(),
                report_position,
                named,
                index,
            })
            .collect();
        roots.sort_by_cached_key(|root| native_root_identity(&root.named.path));
        for (ordinal, root) in roots.iter_mut().enumerate() {
            root.key = format!("r{ordinal}");
        }
        Self { roots }
    }

    /// Canonical manifest order, sorted by platform-tagged native canonical paths.
    pub fn roots(&self) -> &[InventoryRoot<'capture>] {
        &self.roots
    }

    /// Visit every retained directory and regular file in manifest order.
    ///
    /// Within each root, traversal is depth-first pre-order using the index's native
    /// name-ordered children. Symlinks and other filesystem objects are outside this
    /// projection and are skipped without following them. This is the full retained
    /// inventory, independent of report selection or display limits; it makes no claim
    /// about entries outside the capture's admitted scan scope or partial coverage.
    ///
    /// Traversal uses one child iterator per directory depth and one mutable relative
    /// path, with no recursion, sibling buffer, or copied tree. Visitor allocations are
    /// the caller's responsibility. Keys are allocated only when requested from a row.
    ///
    /// # Errors
    /// Stops immediately at the first visitor error and returns that error unchanged.
    pub fn visit<E>(
        &self,
        mut visitor: impl FnMut(InventoryEntry<'_>) -> Result<(), E>,
    ) -> Result<(), E> {
        for root in &self.roots {
            let index = root.index;
            let mut path = PathBuf::new();
            visitor(InventoryEntry {
                root,
                id: EntryId::ROOT,
                kind: EntryKind::Dir,
                path: &path,
                attrs: index.attrs_of(EntryId::ROOT).expect("captured root"),
            })?;
            let mut frames = vec![index.children_of(EntryId::ROOT).expect("captured root")];
            while let Some(frame) = frames.last_mut() {
                let Some((name, id)) = frame.next() else {
                    frames.pop();
                    path.pop();
                    continue;
                };
                let kind = index.kind_of(id).expect("captured child");
                if !matches!(kind, EntryKind::Dir | EntryKind::File) {
                    continue;
                }
                path.push(name);
                visitor(InventoryEntry {
                    root,
                    id,
                    kind,
                    path: &path,
                    attrs: index.attrs_of(id).expect("captured child"),
                })?;
                if kind == EntryKind::Dir {
                    frames.push(index.children_of(id).expect("captured directory"));
                } else {
                    path.pop();
                }
            }
        }
        Ok(())
    }

    /// Visit directories and regular files admitted by `filter`, pruning excluded and
    /// out-of-scope subtrees before descending and emitting structural ancestor directories
    /// lazily only when a selected descendant exists beneath them.
    ///
    /// # Errors
    /// Stops immediately at the first visitor error and returns that error unchanged.
    pub fn visit_filtered<E>(
        &self,
        filter: &CompiledFilter,
        visitor: impl FnMut(FilteredInventoryEntry<'_>) -> Result<(), E>,
    ) -> Result<(), E> {
        self.visit_with_filters(std::slice::from_ref(filter), visitor)
    }

    /// Visit entries admitted by every compiled filter in `filters` (logical intersection,
    /// enforcing narrow-only export filters over a capture filter), maintaining depth-first
    /// pre-order and O(depth) lazy ancestor emission.
    pub(crate) fn visit_with_filters<E>(
        &self,
        filters: &[CompiledFilter],
        mut visitor: impl FnMut(FilteredInventoryEntry<'_>) -> Result<(), E>,
    ) -> Result<(), E> {
        if filters.iter().all(CompiledFilter::is_unfiltered) {
            return self.visit(|entry| {
                visitor(FilteredInventoryEntry { entry, selected: true, structural_context: false })
            });
        }

        for root in &self.roots {
            let index = root.index;
            let registry = index.types();

            // Precompute ONE shared subtree directory metric map using the combined
            // effective `ignored` mode and union of `exclude` globs across all active
            // filters whenever any filter constrains directory size or time under
            // `DirectoryMetricBasis::Subtree` (`A4`, both capture->export and export->capture).
            let any_needs_dir_metrics = filters.iter().any(|compiled| {
                let f = compiled.filter();
                let admits_dirs = f.kinds.is_empty() || f.kinds.contains(&EntryKind::Dir);
                let file_only_pred = !f.names.is_empty()
                    || !f.kind_ids.is_empty()
                    || !f.family_ids.is_empty()
                    || !f.group_ids.is_empty();
                compiled.directory_metrics() == DirectoryMetricBasis::Subtree
                    && admits_dirs
                    && !file_only_pred
                    && (f.min_size.is_some() || f.max_size.is_some() || !f.window.is_unbounded())
            });
            let measured: Option<BTreeMap<EntryId, SubtreeValues>> =
                any_needs_dir_metrics.then(|| {
                    let ignored = filters
                        .iter()
                        .map(|c| c.filter().ignored)
                        .find(|&m| m != IgnoredEntries::Include)
                        .unwrap_or(IgnoredEntries::Include);
                    let mut exclude = Vec::new();
                    for compiled in filters {
                        for pat in &compiled.filter().exclude {
                            if !exclude.contains(pat) {
                                exclude.push(pat.clone());
                            }
                        }
                    }
                    let combined = Filter { ignored, exclude, ..Filter::default() };
                    let combined_compiled = combined
                        .compile(
                            FilterEvaluationMode::Report,
                            index.observes_controls(),
                            registry,
                            NameIdentity::Native,
                        )
                        .expect("combined pruning filter of validated filters compiles cleanly");
                    measure_subtrees(
                        index.view(),
                        &combined_compiled,
                        NameIdentity::Native,
                        (EntryId::ROOT, PathBuf::new()),
                    )
                });

            let mut path = PathBuf::new();
            let mut pending_ancestors: Vec<PendingAncestor<'_>> = Vec::new();
            let root_attrs = index.attrs_of(EntryId::ROOT).expect("captured root");
            let root_selected = entry_admitted_by_all(
                index,
                registry,
                filters,
                measured.as_ref(),
                EntryId::ROOT,
                &path,
                EntryKind::Dir,
                root_attrs,
            );

            if root_selected {
                visitor(FilteredInventoryEntry {
                    entry: InventoryEntry {
                        root,
                        id: EntryId::ROOT,
                        kind: EntryKind::Dir,
                        path: &path,
                        attrs: root_attrs,
                    },
                    selected: true,
                    structural_context: false,
                })?;
            } else {
                pending_ancestors.push(PendingAncestor {
                    id: EntryId::ROOT,
                    path: PathBuf::new(),
                    attrs: root_attrs,
                });
            }

            let mut frames =
                vec![(index.children_of(EntryId::ROOT).expect("captured root"), !root_selected)];

            while let Some((frame, pending_pushed)) = frames.last_mut() {
                let Some((name, id)) = frame.next() else {
                    let was_pending = *pending_pushed;
                    frames.pop();
                    if was_pending && pending_ancestors.last().is_some_and(|a| a.path == path) {
                        pending_ancestors.pop();
                    }
                    path.pop();
                    continue;
                };
                let kind = index.kind_of(id).expect("captured child");
                if !matches!(kind, EntryKind::Dir | EntryKind::File) {
                    continue;
                }
                path.push(name);
                let attrs = index.attrs_of(id).expect("captured child");

                if kind == EntryKind::Dir {
                    if directory_pruned_by_any(index, filters, id, &path, name) {
                        path.pop();
                        continue;
                    }
                    let selected = entry_admitted_by_all(
                        index,
                        registry,
                        filters,
                        measured.as_ref(),
                        id,
                        &path,
                        EntryKind::Dir,
                        attrs,
                    );
                    if selected {
                        flush_pending_ancestors(root, &mut pending_ancestors, &mut visitor)?;
                        visitor(FilteredInventoryEntry {
                            entry: InventoryEntry {
                                root,
                                id,
                                kind: EntryKind::Dir,
                                path: &path,
                                attrs,
                            },
                            selected: true,
                            structural_context: false,
                        })?;
                    } else {
                        pending_ancestors.push(PendingAncestor { id, path: path.clone(), attrs });
                    }
                    frames.push((index.children_of(id).expect("captured directory"), !selected));
                } else {
                    let selected = entry_admitted_by_all(
                        index,
                        registry,
                        filters,
                        measured.as_ref(),
                        id,
                        &path,
                        EntryKind::File,
                        attrs,
                    );
                    if selected {
                        flush_pending_ancestors(root, &mut pending_ancestors, &mut visitor)?;
                        visitor(FilteredInventoryEntry {
                            entry: InventoryEntry {
                                root,
                                id,
                                kind: EntryKind::File,
                                path: &path,
                                attrs,
                            },
                            selected: true,
                            structural_context: false,
                        })?;
                    }
                    path.pop();
                }
            }
        }
        Ok(())
    }
}

fn flush_pending_ancestors<'capture, E>(
    root: &InventoryRoot<'capture>,
    pending: &mut Vec<PendingAncestor<'capture>>,
    visitor: &mut impl FnMut(FilteredInventoryEntry<'_>) -> Result<(), E>,
) -> Result<(), E> {
    for ancestor in pending.drain(..) {
        visitor(FilteredInventoryEntry {
            entry: InventoryEntry {
                root,
                id: ancestor.id,
                kind: EntryKind::Dir,
                path: &ancestor.path,
                attrs: ancestor.attrs,
            },
            selected: false,
            structural_context: true,
        })?;
    }
    Ok(())
}

fn directory_pruned_by_any(
    index: &Index,
    filters: &[CompiledFilter],
    id: EntryId,
    path: &Path,
    name: &std::ffi::OsStr,
) -> bool {
    let name_lossy = name.to_string_lossy();
    let classification = index.view().ignored_classification_of(path, id);

    for compiled in filters {
        if compiled.filter().ignored == IgnoredEntries::Exclude && classification == Some(true) {
            return true;
        }
        if compiled.prunes_ancestor_by_exclude(path, &name_lossy) {
            return true;
        }
        if let Some(sub_native) = compiled.subtree_native()
            && !sub_native.as_os_str().is_empty()
            && !path.starts_with(sub_native)
            && !sub_native.starts_with(path)
        {
            return true;
        }
    }
    false
}

#[allow(clippy::too_many_arguments)]
fn entry_admitted_by_all(
    index: &Index,
    registry: &crate::classify::TypeRegistry,
    filters: &[CompiledFilter],
    measured: Option<&BTreeMap<EntryId, SubtreeValues>>,
    id: EntryId,
    path: &Path,
    kind: EntryKind,
    attrs: &Attrs,
) -> bool {
    let classification = index.view().ignored_classification_of(path, id);
    let native_name = path.file_name();
    let name_lossy = native_name.unwrap_or_default().to_string_lossy();

    for compiled in filters {
        let ignored_mode = compiled.filter().ignored;
        // Refused/incomplete controls produce `classification == None`; under `Exclude` or
        // `Only`, unknown ignore status is never falsely admitted (matching query_subtrees).
        if ignored_mode != IgnoredEntries::Include && classification.is_none() {
            return false;
        }
        let ignored = classification.unwrap_or(false);
        let (bytes, allocated, times) = if kind == EntryKind::Dir
            && compiled.directory_metrics() == DirectoryMetricBasis::Subtree
        {
            if let Some(values) = measured.and_then(|map| map.get(&id)) {
                // Guard both incomplete subtrees and the `Times::NONE` sentinel (which
                // occurs on empty/all-excluded roots because `EntryId::ROOT`'s own mtime is
                // not counted, `A2`).
                if (!values.complete || values.times == Times::NONE)
                    && !compiled.filter().window.is_unbounded()
                {
                    return false;
                }
                let times = if values.complete { values.times } else { Times::NONE };
                (values.bytes, values.allocated, times)
            } else {
                (attrs.size, attrs.allocated, attrs.times())
            }
        } else {
            (attrs.size, attrs.allocated, attrs.times())
        };
        let candidate =
            Candidate { relative: path, name: &name_lossy, kind, bytes, allocated, times, ignored };
        if !compiled.admits_with_native_name(&candidate, native_name, registry) {
            return false;
        }
    }
    true
}

pub(crate) fn push_path_key(out: &mut String, root: &str, kind: EntryKind, path: &Path) {
    let kind_tag = match kind {
        EntryKind::Dir => 'd',
        EntryKind::File => 'f',
        _ => panic!("graph inventory key requires a file or directory"),
    };
    push_tagged_os_identity(out, path.as_os_str(), root.len().saturating_add(3), |out| {
        out.push(kind_tag);
        out.push(':');
        out.push_str(root);
        out.push(':');
    });
}

pub(crate) fn path_key(root: &str, kind: EntryKind, path: &Path) -> String {
    let mut out = String::new();
    push_path_key(&mut out, root, kind, path);
    out
}

#[cfg(test)]
pub(crate) fn key_from_identity(root: &str, kind: EntryKind, encoding: &str, hex: &str) -> String {
    let kind = match kind {
        EntryKind::Dir => "d",
        EntryKind::File => "f",
        _ => panic!("graph inventory key requires a file or directory"),
    };
    let tag = match encoding {
        "utf8" => "u",
        "unix-bytes" => "b",
        "windows-wtf16le" => "w",
        _ => panic!("unexpected report path encoding {encoding}"),
    };
    format!("{kind}:{root}:{tag}:{hex}")
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::fs;
    use std::time::UNIX_EPOCH;

    use super::*;
    use crate::content::AnalysisSet;
    use crate::path_identity::hex_bytes;
    use crate::query::{
        Basis, Bound, Delivery, Query, Request, Roots, RootsRequest, Scope, Section, Selection,
        ViewSpec,
    };
    use crate::{CachePolicy, Observation, Op};

    fn file_query(limit: Bound) -> Query {
        Query {
            views: vec![ViewSpec::Files],
            selection: Selection {
                filter: crate::query::Filter {
                    kinds: vec![EntryKind::File],
                    ..crate::query::Filter::default()
                },
                limit: Some(limit),
                ..Selection::default()
            },
            ..Query::default()
        }
    }

    fn capture(paths: &[PathBuf], limit: Bound) -> PreparedCapture {
        let roots = Roots::resolve(paths).expect("fixture roots");
        let request = Request::new(
            Basis::new(paths[0].clone(), Scope::default(), AnalysisSet::NONE),
            file_query(limit),
            UNIX_EPOCH,
        );
        let mut capture = crate::prepare_capture(
            &RootsRequest::new(roots, request),
            &Delivery::new(CachePolicy::Off, None),
        )
        .expect("prepare retained inventory");
        capture.take_pending_save().join().expect("no pending writes");
        capture
    }

    #[test]
    fn canonical_manifest_maps_each_actual_root_to_reordered_report_positions() {
        let temp = tempfile::tempdir().expect("fixture");
        let paths = ["alpha", "beta"].map(|name| temp.path().join(name));
        for path in &paths {
            fs::create_dir(path).expect("fixture root");
            fs::write(path.join("same.txt"), b"source").expect("fixture file");
        }
        let forward = capture(&paths, Bound::Limit(1));
        let reverse = capture(&[paths[1].clone(), paths[0].clone()], Bound::Limit(1));
        let mut mappings = Vec::new();
        for capture in [&forward, &reverse] {
            let graph = capture.graph_inventory();
            assert_eq!(
                graph.roots().iter().map(|root| root.key.as_str()).collect::<Vec<_>>(),
                ["r0", "r1"]
            );
            let mut files = BTreeMap::new();
            graph
                .visit(|entry| {
                    assert!(std::ptr::eq(
                        entry.root.index(),
                        capture.indexes().nth(entry.root.report_position).expect("root index"),
                    ));
                    assert_eq!(
                        entry.root.named,
                        &capture.request().roots().as_slice()[entry.root.report_position]
                    );
                    if entry.kind == EntryKind::File {
                        files.insert(
                            entry.root.named.path.clone(),
                            (entry.key(), entry.root.report_position),
                        );
                    }
                    Ok::<_, ()>(())
                })
                .expect("visit full retained inventory");
            assert_eq!(files.len(), 2, "the report limit does not bound graph inventory");
            let report = capture.report().expect("same captured report");
            let Section::Files { rows, total, .. } = &report.sections[0] else {
                panic!("files report")
            };
            assert_eq!(*total, 2);
            assert_eq!(rows.len(), 1);
            for row in rows {
                let root = graph
                    .roots()
                    .iter()
                    .find(|root| root.report_position == row.root)
                    .expect("manifest root");
                assert_eq!(path_key(&root.key, row.kind, &row.path), files[&root.named.path].0);
            }
            mappings.push(files);
        }
        for (path, (key, position)) in &mappings[0] {
            assert_eq!(
                key, &mappings[1][path].0,
                "keys identify the actual root, not an argument slot"
            );
            assert_eq!(*position, 1 - mappings[1][path].1);
        }
        assert_ne!(
            mappings[0][&paths[0].canonicalize().expect("root")].0,
            mappings[0][&paths[1].canonicalize().expect("root")].0
        );
    }

    #[test]
    fn nested_walk_stays_frozen_during_filesystem_mutation_and_stops_on_first_error() {
        let temp = tempfile::tempdir().expect("fixture");
        fs::create_dir_all(temp.path().join("a/deep/empty")).expect("nested directories");
        for name in ["z.txt", "a/last.txt", "a/deep/first.txt", "b.txt"] {
            fs::write(temp.path().join(name), b"held").expect("fixture file");
        }
        let capture = capture(&[temp.path().to_path_buf()], Bound::All);
        let graph = capture.graph_inventory();
        let expected: Vec<_> =
            ["", "a", "a/deep", "a/deep/empty", "a/deep/first.txt", "a/last.txt", "b.txt", "z.txt"]
                .into_iter()
                .map(PathBuf::from)
                .collect();
        let mut rows = Vec::new();
        graph
            .visit(|entry| {
                if entry.id == EntryId::ROOT {
                    fs::remove_dir_all(temp.path().join("a"))
                        .expect("remove sources while reading");
                    fs::write(temp.path().join("z.txt"), b"replacement is longer")
                        .expect("replace source");
                    fs::write(temp.path().join("new.txt"), b"new").expect("new source");
                    assert_eq!(entry.key(), "d:r0:u:");
                    assert_eq!(entry.parent_key(), None);
                } else {
                    assert_eq!(
                        entry.parent_key(),
                        Some(path_key("r0", EntryKind::Dir, entry.path.parent().expect("parent")))
                    );
                }
                if entry.kind == EntryKind::File {
                    assert_eq!(
                        entry.attrs.size, 4,
                        "read captured attributes, never stat live paths"
                    );
                }
                rows.push(entry.path.to_path_buf());
                Ok::<_, ()>(())
            })
            .expect("immutable walk");
        assert_eq!(rows, expected);
        let report = capture.report().expect("frozen report after sources change");
        let Section::Files { rows, .. } = &report.sections[0] else { panic!("files report") };
        assert_eq!(rows.len(), 4);
        assert!(rows.iter().all(|row| row.bytes == 4));

        let mut visited = Vec::new();
        let failure = graph.visit(|entry| {
            visited.push(entry.path.to_path_buf());
            if entry.path == Path::new("a/deep") { Err("first visitor failure") } else { Ok(()) }
        });
        assert_eq!(failure, Err("first visitor failure"));
        assert_eq!(visited, expected[..3]);
    }

    #[test]
    fn mutable_inventory_keeps_native_child_order_and_skips_other_entry_kinds() {
        let temp = tempfile::tempdir().expect("fixture");
        let named = NamedRoot {
            label: temp.path().to_path_buf(),
            path: temp.path().canonicalize().expect("root"),
        };
        let mut index = Index::new(named.path.clone());
        let ops = [
            ("z", EntryKind::File),
            ("a", EntryKind::Dir),
            ("a/z", EntryKind::File),
            ("a/a", EntryKind::File),
            ("b-link", EntryKind::Symlink),
            ("c-socket", EntryKind::Other),
            ("d", EntryKind::File),
        ]
        .into_iter()
        .map(|(path, kind)| Op::Upsert { path: path.into(), kind, attrs: Attrs::default() })
        .collect();
        index.apply_ok(&Observation::new(ops));
        assert_eq!(index.kind(Path::new("b-link")), Some(EntryKind::Symlink));
        assert_eq!(index.kind(Path::new("c-socket")), Some(EntryKind::Other));
        let graph = GraphInventory {
            roots: vec![InventoryRoot {
                key: "r0".into(),
                report_position: 0,
                named: &named,
                index: &index,
            }],
        };
        let mut paths = Vec::new();
        graph
            .visit(|entry| {
                paths.push(entry.path.to_path_buf());
                Ok::<_, ()>(())
            })
            .expect("all projected entries");
        assert_eq!(paths, ["", "a", "a/a", "a/z", "d", "z"].map(PathBuf::from));
    }

    #[cfg(any(unix, windows))]
    #[test]
    fn native_names_keep_lossless_report_keys_and_native_parent_keys() {
        #[cfg(unix)]
        let (names, expected) = {
            use std::os::unix::ffi::OsStringExt as _;
            (
                [b"x\xfe".as_slice(), b"x\xff", b"x\\y"]
                    .map(|name| std::ffi::OsString::from_vec(name.to_vec()))
                    .to_vec(),
                vec!["f:r0:b:78fe", "f:r0:b:78ff", "f:r0:u:785c79"],
            )
        };
        #[cfg(windows)]
        let (names, expected) = {
            use std::os::windows::ffi::OsStringExt as _;
            (
                [[0x78, 0xd800], [0x78, 0xd801]]
                    .map(|name| std::ffi::OsString::from_wide(&name))
                    .to_vec(),
                vec!["f:r0:w:780000d8", "f:r0:w:780001d8"],
            )
        };
        assert_eq!(names[0].to_string_lossy(), names[1].to_string_lossy());
        // Some filesystems reject names that the engine must preserve when present in
        // a retained inventory. Exercise both real readers over the same observations.
        let temp = tempfile::tempdir().expect("fixture");
        let fixture_root = NamedRoot {
            label: temp.path().to_path_buf(),
            path: temp.path().canonicalize().expect("root"),
        };
        let mut directory = names[0].clone();
        directory.push(".dir");
        let directory = PathBuf::from(directory);
        let nested = directory.join("child.txt");
        let mut index = Index::new(fixture_root.path.clone());
        let ops = names
            .iter()
            .map(|name| (PathBuf::from(name), EntryKind::File))
            .chain([(directory, EntryKind::Dir), (nested.clone(), EntryKind::File)])
            .map(|(path, kind)| Op::Upsert {
                path,
                kind,
                attrs: Attrs { size: 4, allocated: 4, ..Attrs::default() },
            })
            .collect();
        index.apply_ok(&Observation::new(ops));
        let graph = GraphInventory {
            roots: vec![InventoryRoot {
                key: "r0".into(),
                report_position: 0,
                named: &fixture_root,
                index: &index,
            }],
        };
        let mut files = BTreeMap::new();
        graph
            .visit(|entry| {
                if entry.kind == EntryKind::File {
                    files.insert(entry.key(), entry.parent_key());
                }
                Ok::<_, ()>(())
            })
            .expect("native walk");
        for key in expected {
            assert_eq!(files.get(key), Some(&Some("d:r0:u:".into())));
        }
        #[cfg(unix)]
        let parent = "d:r0:b:78fe2e646972";
        #[cfg(windows)]
        let parent = "d:r0:w:780000d82e00640069007200";
        assert_eq!(files[&path_key("r0", EntryKind::File, &nested)], Some(parent.into()));

        let request = crate::test_support::read_of(&index, file_query(Bound::All));
        let report =
            crate::query::report(&index, &request, UNIX_EPOCH, None).expect("native report");
        let json: serde_json::Value = serde_json::from_str(
            &crate::report_format::render(&report, crate::report_format::Format::Json, false)
                .expect("JSON"),
        )
        .expect("parse report");
        let rows = json["reports"][0]["files"].as_array().expect("file rows");
        assert_eq!(rows.len(), files.len());
        for row in rows {
            let key = if let Some(raw) = row.get("path_raw") {
                key_from_identity(
                    "r0",
                    EntryKind::File,
                    raw["encoding"].as_str().expect("encoding"),
                    raw["hex"].as_str().expect("hex"),
                )
            } else {
                key_from_identity(
                    "r0",
                    EntryKind::File,
                    "utf8",
                    &hex_bytes(row["path"].as_str().expect("path").bytes()),
                )
            };
            assert!(files.contains_key(&key), "every report path has its exact graph identity");
        }
    }
}
