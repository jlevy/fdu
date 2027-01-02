//! Coherent bounded projections over one opened root.

use std::collections::BTreeMap;
use std::ops::Bound;
use std::path::{Component, Path, PathBuf};

use super::OpenedIndex;
use super::continuation::{ChildPartition, ChildPosition, ContinuationKind, ContinuationRecord};
use crate::{
    ContinuePolicy, Coverage, CoverageReason, EngineVersion, EntryId, Error, Knowledge,
    LimitedProjection, PageRequest, ProjectionRefusal, ProjectionResult, QueryLimit, ReadRequest,
    ReadResponse, Result, TreePage, Work,
};

struct ContinuationTxn<'a> {
    opened: &'a OpenedIndex,
    consumed: Vec<(crate::ContinuationId, ContinuationRecord)>,
    staged: Vec<(usize, ContinuationRecord)>,
    committed: bool,
}

impl<'a> ContinuationTxn<'a> {
    const fn new(opened: &'a OpenedIndex) -> Self {
        Self { opened, consumed: Vec::new(), staged: Vec::new(), committed: false }
    }

    fn stage(&mut self, result_index: usize, record: ContinuationRecord) {
        self.staged.push((result_index, record));
    }

    /// Commit every continuation staged during this read in one critical section so a
    /// failing or unwinding read never evicts unrelated tokens and earlier projections
    /// cannot evict later `Continue` tokens in the same request (`B1`, `A7`, `B4`).
    fn commit(mut self, results: &mut [ProjectionResult]) -> Result<()> {
        if self.staged.is_empty() {
            self.committed = true;
            return Ok(());
        }
        let (indices, records): (Vec<usize>, Vec<ContinuationRecord>) =
            std::mem::take(&mut self.staged).into_iter().unzip();
        let committed = {
            let mut table = self
                .opened
                .state
                .continuations
                .lock()
                .map_err(|_| Error::OpenedLifecyclePoisoned)?;
            table.commit_staged(self.opened.state.session, records)
        };
        match committed {
            Ok(ids) => {
                for (result_index, id) in indices.into_iter().zip(ids) {
                    patch_continuation(&mut results[result_index], id);
                }
                self.committed = true;
                Ok(())
            }
            Err(error) => Err(error),
        }
    }

    fn rollback(self) {
        // Handled uniformly by `Drop` when `!self.committed` (`B4`).
        drop(self);
    }
}

impl Drop for ContinuationTxn<'_> {
    fn drop(&mut self) {
        if self.committed || self.consumed.is_empty() {
            return;
        }
        let mut table = match self.opened.state.continuations.lock() {
            Ok(table) => table,
            Err(poisoned) => poisoned.into_inner(),
        };
        for (id, record) in std::mem::take(&mut self.consumed).into_iter().rev() {
            table.restore(id, record);
        }
    }
}

fn patch_continuation(result: &mut ProjectionResult, id: crate::ContinuationId) {
    match result {
        ProjectionResult::Tree(Knowledge::Present(page)) => page.next = Some(id),
        ProjectionResult::Flat(page) => page.next = Some(id),
        _ => debug_assert!(false, "only Tree/Flat pages stage continuations"),
    }
}

/// Answer every projection of one request at one version.
///
/// Three things fail the whole request, because each makes every projection in it
/// untrustworthy: a request whose shape is invalid, a closed root, and a version pin the
/// index cannot honour. Anything one projection finds at that version -- a path of the
/// wrong kind, a page whose continuation would be too large to keep, or a continuation
/// this root issued and no longer retains -- is that projection's [`ProjectionRefusal`],
/// and the rest of the request still answers.
///
/// # Locking Boundary (`fdu-p7q1`, `C2`)
///
/// `Report` projections (including off-lock `volumes` capacity observation) pin the exact
/// `EngineVersion` under the read guard and execute off-lock over [`crate::index::PinnedIndex`],
/// so concurrent commits and point lookups proceed without waiting on report walks or
/// `statfs`. `Lookup`, `LookupMany`, `RollUp`, `Tree`, `Flat`, `Aggregate`, and
/// `Diagnostics` still execute inside the short `RwLock::read` phase (bounded by
/// `MAX_PAGE_WORK = 1,000,000` rows; worst-case full-scan `Flat`/`Aggregate` holds the read
/// guard for ~190–650 ms on 300k–1M entries pending pinned serving orders in `fdu-v19o`).
pub(super) fn read(opened: &OpenedIndex, request: ReadRequest) -> Result<ReadResponse> {
    if request.projections.len() > crate::MAX_READ_PROJECTIONS {
        return Err(Error::ReadProjectionLimit {
            attempted: request.projections.len(),
            limit: crate::MAX_READ_PROJECTIONS,
        });
    }
    validate_request(opened, &request)?;

    let has_reports = request
        .projections
        .iter()
        .any(|projection| matches!(projection, crate::ReadProjection::Report(_)));
    let lease = if has_reports {
        match opened.state.index.acquire_pin() {
            Ok(lease) => lease,
            Err(crate::index::PinCancelled) => return Err(Error::OpenedIndexClosed),
        }
    } else {
        None
    };

    let mut txn = ContinuationTxn::new(opened);
    let pinned_phase = opened.state.index.read_with(|index| {
        let scope = index.scope();
        let version = EngineVersion {
            session: opened.state.session,
            sequence: index.clock(),
            scope: scope.entry_scope(),
            semantics: scope.semantic_identity(),
        };
        if let Some(expected) = request.expected
            && expected != version
        {
            return Err(Error::VersionUnavailable {
                requested: Box::new(expected),
                current: Box::new(version),
            });
        }

        let state = index.state();
        let mut work = Work::default();
        let mut slots: Vec<Option<ProjectionResult>> = vec![None; request.projections.len()];
        let mut stashed_reports: Vec<(usize, crate::ReportRequest)> = Vec::new();

        for (slot_idx, projection) in request.projections.into_iter().enumerate() {
            match projection {
                crate::ReadProjection::Lookup { path, include_ignored_from } => {
                    let value = lookup_one(
                        index,
                        path,
                        state.coverage,
                        crate::RowShape::Full,
                        include_ignored_from,
                        &mut work,
                    )?;
                    slots[slot_idx] = Some(ProjectionResult::Lookup(value));
                }
                crate::ReadProjection::LookupMany { paths, shape } => {
                    if paths.len() > crate::MAX_LOOKUP_PATHS {
                        return Err(Error::LookupPathLimit {
                            attempted: paths.len(),
                            limit: crate::MAX_LOOKUP_PATHS,
                        });
                    }
                    let mut values = Vec::with_capacity(paths.len());
                    for path in paths {
                        values.push(lookup_one(
                            index,
                            path,
                            state.coverage,
                            shape,
                            shape.includes_ignored_from(),
                            &mut work,
                        )?);
                    }
                    slots[slot_idx] = Some(ProjectionResult::LookupMany(values));
                }
                crate::ReadProjection::RollUp { path } => {
                    let path = path.to_native_normalized()?;
                    charge_path(&mut work, &path);
                    work.maintained_index_work = work.maintained_index_work.saturating_add(1);
                    // An opened root always observes control state, so this never refuses.
                    let value = match index.partition_rollup_summary(&path)? {
                        Some(rollup) => {
                            work.rows_returned = work.rows_returned.saturating_add(1);
                            Knowledge::Present(rollup)
                        }
                        None if index.kind(&path).is_some() => {
                            slots[slot_idx] =
                                Some(ProjectionResult::Refused(ProjectionRefusal::NotADirectory {
                                    path,
                                }));
                            continue;
                        }
                        None if matches!(
                            index.lookup_or_known_absent(&path),
                            crate::index::LookupOutcome::KnownAbsent
                        ) =>
                        {
                            Knowledge::Absent
                        }
                        None => Knowledge::Unknown { reason: coverage_reason(state.coverage) },
                    };
                    slots[slot_idx] = Some(ProjectionResult::RollUp(value));
                }
                crate::ReadProjection::Tree {
                    path,
                    depth,
                    include_ignored,
                    include_ignored_from,
                    page,
                } => {
                    validate_page(page)?;
                    validate_depth(depth)?;
                    let path = path.to_native_normalized()?;
                    let (result, staged) = tree_projection(
                        opened,
                        index,
                        &path,
                        depth,
                        include_ignored,
                        include_ignored_from,
                        page,
                        version,
                        version,
                        false,
                        state.coverage,
                        None,
                        &mut work,
                    );
                    slots[slot_idx] = Some(result);
                    if let Some(record) = staged {
                        txn.stage(slot_idx, record);
                    }
                }
                crate::ReadProjection::Continue { continuation, page, on_moved } => {
                    validate_page(page)?;
                    let record = {
                        let mut table = opened
                            .state
                            .continuations
                            .lock()
                            .map_err(|_| Error::OpenedLifecyclePoisoned)?;
                        table.take(opened.state.session, continuation)?
                    };
                    let record = match record {
                        Ok(record) => record,
                        Err(refusal) => {
                            slots[slot_idx] = Some(ProjectionResult::Refused(refusal));
                            continue;
                        }
                    };
                    if record.version != version && on_moved == ContinuePolicy::Fail {
                        let requested = record.version;
                        txn.consumed.push((continuation, record));
                        return Err(Error::ContinuationStale {
                            requested: Box::new(requested),
                            current: Box::new(version),
                        });
                    }
                    let first_version = record.first_version;
                    let mixed_versions = record.mixed_versions || version != record.first_version;
                    let retry = record.clone();
                    let result = match record.kind {
                        ContinuationKind::Tree {
                            path,
                            depth,
                            include_ignored,
                            include_ignored_from,
                            next,
                        } => Ok(tree_projection(
                            opened,
                            index,
                            &path,
                            depth,
                            include_ignored,
                            include_ignored_from,
                            page,
                            first_version,
                            version,
                            mixed_versions,
                            state.coverage,
                            Some(&next),
                            &mut work,
                        )),
                        ContinuationKind::Flat { filter, shape, next } => flat_projection(
                            index,
                            &filter,
                            shape,
                            page,
                            first_version,
                            version,
                            mixed_versions,
                            Some(next.as_str()),
                            &mut work,
                        ),
                    };
                    match result {
                        Err(error) => {
                            txn.consumed.push((continuation, retry));
                            return Err(error);
                        }
                        Ok((
                            value @ (ProjectionResult::Limit(_) | ProjectionResult::Refused(_)),
                            _,
                        )) => {
                            // A page that did not come back as a page leaves its position
                            // where it was, so the same continuation can be retried.
                            let mut table = opened
                                .state
                                .continuations
                                .lock()
                                .map_err(|_| Error::OpenedLifecyclePoisoned)?;
                            table.restore(continuation, retry);
                            slots[slot_idx] = Some(value);
                        }
                        Ok((value, staged)) => {
                            txn.consumed.push((continuation, retry));
                            slots[slot_idx] = Some(value);
                            if let Some(record) = staged {
                                txn.stage(slot_idx, record);
                            }
                        }
                    }
                }
                crate::ReadProjection::Flat { filter, shape, page } => {
                    validate_page(page)?;
                    let (result, staged) = flat_projection(
                        index, &filter, shape, page, version, version, false, None, &mut work,
                    )?;
                    slots[slot_idx] = Some(result);
                    if let Some(record) = staged {
                        txn.stage(slot_idx, record);
                    }
                }
                crate::ReadProjection::Aggregate { filter, count_cap, max_work } => {
                    validate_count(count_cap, max_work)?;
                    slots[slot_idx] =
                        Some(aggregate_projection(index, &filter, count_cap, max_work, &mut work)?);
                }
                crate::ReadProjection::Report(report_request) => {
                    stashed_reports.push((slot_idx, report_request));
                }
                crate::ReadProjection::Diagnostics => {
                    slots[slot_idx] = Some(ProjectionResult::Diagnostics(crate::ReadDiagnostics {
                        root: index.root_path().to_path_buf(),
                        scope,
                        entries: index.len(),
                        issues: index.issues().to_vec(),
                        controls: index.control_table().observation(),
                    }));
                }
            }
        }

        let pinned = (!stashed_reports.is_empty()).then(|| index.pin_with_lease(lease));
        Ok((version, state, slots, work, stashed_reports, pinned))
    })?;

    let (version, state, mut slots, mut work, stashed_reports, pinned) = match pinned_phase {
        Ok(parts) => parts,
        Err(error) => {
            txn.rollback();
            return Err(error);
        }
    };

    // Execute every Report projection and any `volumes` capacity pre-pass off-lock against
    // the pinned version captured under the guard above (`fdu-p7q1`, `fdu-5ao5`).
    if let Some(pinned) = pinned {
        let off_lock_result: Result<()> = (|| {
            let capacity = observe_pinned_capacity(opened, &pinned, &stashed_reports);
            #[cfg(test)]
            opened.state.test_controls.reach(super::TestPoint::DuringPinnedReportWalk);
            let view = pinned.view();
            for (slot_idx, report_request) in stashed_reports {
                let result = report_projection_view(
                    view,
                    &report_request,
                    state,
                    capacity.as_ref(),
                    &mut work,
                )?;
                slots[slot_idx] = Some(result);
            }
            Ok(())
        })();
        // Drop the pin before returning (or rolling back) so historical chunks release
        // immediately and free the pin slot for waiting readers.
        drop(pinned);
        if let Err(error) = off_lock_result {
            txn.rollback();
            return Err(error);
        }
    }

    let mut results: Vec<ProjectionResult> = slots
        .into_iter()
        .map(|slot| slot.expect("every read projection produces one result"))
        .collect();
    txn.commit(&mut results)?;
    Ok(ReadResponse { version, state, results, work, change_cursor: version })
}

fn lookup_one(
    index: &crate::Index,
    entry_path: crate::EntryPath,
    coverage: Coverage,
    shape: crate::RowShape,
    include_ignored_from: bool,
    work: &mut Work,
) -> Result<Knowledge<crate::EntryValue>> {
    match entry_path {
        crate::EntryPath::Portable(portable) => {
            let native = crate::path_identity::decode_portable_path_cow(&portable);
            charge_path(work, native.as_ref());
            Ok(match index.lookup_or_known_absent(native.as_ref()) {
                crate::index::LookupOutcome::Present(id) => {
                    let mut entry = index.entry_value_at_with_ignored_from(
                        id,
                        native.into_owned(),
                        portable,
                        include_ignored_from,
                    );
                    if !shape.is_full() {
                        entry.rollup = None;
                        entry.children_complete = None;
                    }
                    work.rows_returned = work.rows_returned.saturating_add(1);
                    Knowledge::Present(entry)
                }
                crate::index::LookupOutcome::KnownAbsent => Knowledge::Absent,
                crate::index::LookupOutcome::Unknown => {
                    Knowledge::Unknown { reason: coverage_reason(coverage) }
                }
            })
        }
        crate::EntryPath::Native(raw) => {
            let native = crate::scan::normalize_subtree(&raw)?;
            charge_path(work, &native);
            Ok(match index.lookup_or_known_absent(&native) {
                crate::index::LookupOutcome::Present(id) => {
                    let portable = portable_path(&native);
                    let mut entry = index.entry_value_at_with_ignored_from(
                        id,
                        native,
                        portable,
                        include_ignored_from,
                    );
                    if !shape.is_full() {
                        entry.rollup = None;
                        entry.children_complete = None;
                    }
                    work.rows_returned = work.rows_returned.saturating_add(1);
                    Knowledge::Present(entry)
                }
                crate::index::LookupOutcome::KnownAbsent => Knowledge::Absent,
                crate::index::LookupOutcome::Unknown => {
                    Knowledge::Unknown { reason: coverage_reason(coverage) }
                }
            })
        }
    }
}

fn validate_request(opened: &OpenedIndex, request: &ReadRequest) -> Result<()> {
    let mut cached_types: Option<std::sync::Arc<crate::classify::TypeRegistry>> = None;
    for projection in &request.projections {
        match projection {
            crate::ReadProjection::LookupMany { paths, .. } => {
                if paths.len() > crate::MAX_LOOKUP_PATHS {
                    return Err(Error::LookupPathLimit {
                        attempted: paths.len(),
                        limit: crate::MAX_LOOKUP_PATHS,
                    });
                }
                for path in paths {
                    path.validate_relative()?;
                }
            }
            crate::ReadProjection::Tree { path, depth, page, .. } => {
                path.validate_relative()?;
                validate_depth(*depth)?;
                validate_page(*page)?;
            }
            crate::ReadProjection::Continue { page, .. } => validate_page(*page)?,
            crate::ReadProjection::Flat { filter, page, .. } => {
                validate_page(*page)?;
                filter.validate()?;
            }
            crate::ReadProjection::Aggregate { filter, count_cap, max_work } => {
                filter.validate()?;
                validate_count(*count_cap, *max_work)?;
            }
            crate::ReadProjection::Report(request) => {
                let types = cached_types.get_or_insert_with(|| opened.types());
                validate_report(request, Some(types.clone()))?;
            }
            crate::ReadProjection::Lookup { path, .. }
            | crate::ReadProjection::RollUp { path, .. } => {
                path.validate_relative()?;
            }
            crate::ReadProjection::Diagnostics => {}
        }
    }
    Ok(())
}

/// Off-lock capacity observation paired with the exact row count of the mount-discovery
/// pass that ran on the pinned version (`fdu-5ao5`).
struct PinnedCapacity {
    observation: crate::query::VolumesObservation,
    pass_rows: u64,
}

/// Observe capacity for the report projections that name `volumes`, off-lock over the
/// exact [`crate::index::PinnedIndex`] version the read pinned (`fdu-p7q1`, `fdu-5ao5`).
///
/// Running mount discovery and `statfs` calls against `pinned` means:
/// - No index lock is held while reading mount tables or calling `statfs`, so writers and
///   other readers never wait on a slow or unreachable filesystem.
/// - Mount discovery and every `volumes` report walk read the *same* pinned version, so
///   the capacity pass row count is exact at that version and no commit can skew the two.
fn observe_pinned_capacity(
    opened: &OpenedIndex,
    pinned: &crate::index::PinnedIndex,
    reports: &[(usize, crate::ReportRequest)],
) -> Option<PinnedCapacity> {
    let view = pinned.view();
    let any_volumes_fits = reports.iter().any(|(_, report)| {
        report.query.views.contains(&crate::query::ViewSpec::Volumes)
            && report_work_view(view, &report.query).total() <= report.max_work
    });
    if !any_volumes_fits {
        return None;
    }
    let live = crate::query::root_devices([opened.state.root.as_path()]);
    let root_devices = crate::query::root_keys_view(&[view], &live);
    let entries = crate::query::volume_entries_view(&[view], &root_devices);
    let pass_rows = capacity_pass_view(view);
    #[cfg(test)]
    opened.state.test_controls.reach(super::TestPoint::DuringCapacityObservation);
    let observation = crate::query::observe_entries(root_devices, &live, &entries);
    Some(PinnedCapacity { observation, pass_rows })
}

#[cfg(test)]
fn report_projection(
    index: &crate::Index,
    request: &crate::ReportRequest,
    state: crate::IndexState,
    capacity: Option<&PinnedCapacity>,
    work: &mut Work,
) -> Result<ProjectionResult> {
    report_projection_view(index.view(), request, state, capacity, work)
}

fn report_projection_view(
    index: crate::index::IndexView<'_>,
    request: &crate::ReportRequest,
    _state: crate::IndexState,
    capacity: Option<&PinnedCapacity>,
    work: &mut Work,
) -> Result<ProjectionResult> {
    let types = index.types_shared();
    // Compile the report's filter once against this index's live type registry so unknown
    // registry IDs or invalid combinations fail cleanly before preflight pricing, and reuse
    // that compiled filter directly inside `report_in_shaped`.
    let read = read_request(request, Some(types));
    let compiled = request.query.selection.filter.compile(
        crate::query::FilterEvaluationMode::Report,
        index.observes_controls(),
        index.types(),
        crate::query::NameIdentity::Portable,
    )?;

    let charge = report_work_compiled_view(index, &request.query, &compiled);
    if charge.total() > request.max_work {
        // Refused on its prediction, before reading anything: no row was examined.
        return Ok(ProjectionResult::Limit(QueryLimit {
            projection: LimitedProjection::Report,
            max_work: request.max_work,
            rows_visited: 0,
        }));
    }

    // The same identity rule as every other projection: a report's selection inside an
    // opened read matches portable names, where a one-shot report matches native ones.
    // Capacity was observed off-lock against this exact pinned version
    // ([`observe_pinned_capacity`]), and only a report that names `volumes` reads it.
    let capacity = capacity.filter(|_| read.query.views.contains(&crate::query::ViewSpec::Volumes));
    // What is left once the walk and the costs no walk changes are paid is what the views
    // may shape from the walk's retained result.
    let Some((report, shaped)) = crate::query::report_in_shaped_view(
        index,
        &read,
        Some(&compiled),
        request.now,
        crate::query::NameIdentity::Portable,
        capacity.map(|pinned| &pinned.observation),
        request.max_work.saturating_sub(charge.total()),
    )?
    else {
        // The walk fit, and what it retained showed the views could shape more than the
        // allowance leaves, so no section was built. The walk was read, and so was the
        // capacity pass at this exact pinned version (`fdu-5ao5`); nothing else.
        let read = charge.walk.saturating_add(capacity.map_or(0, |pinned| pinned.pass_rows));
        work.rows_visited = work.rows_visited.saturating_add(read);
        return Ok(ProjectionResult::Limit(QueryLimit {
            projection: LimitedProjection::Report,
            max_work: request.max_work,
            rows_visited: read,
        }));
    };
    // What was read: the walk, what no walk changes, and each view's shaping, which the
    // walk's retained result bounded within the allowance before any view shaped it.
    work.rows_visited = work.rows_visited.saturating_add(charge.rows().saturating_add(shaped));
    work.maintained_index_work = work.maintained_index_work.saturating_add(charge.maintained);
    work.rows_returned = work.rows_returned.saturating_add(report_rows(&report));
    Ok(ProjectionResult::Report(report))
}

/// The whole request one opened-root read makes: the root's own basis, plus the query and
/// the instant this read supplies.
///
/// A caller names neither root, scope, nor analyzers, because an opened root owns them for
/// its lifetime; composing them here is what lets one rule refuse a read that the root
/// cannot answer. The basis is [`OpenedIndex::basis_with_types`], the one statement of
/// what an opened root holds, carrying the root's active type registry.
fn read_request(
    request: &crate::ReportRequest,
    types: Option<std::sync::Arc<crate::classify::TypeRegistry>>,
) -> crate::query::Request {
    crate::query::Request::new(
        crate::OpenedIndex::basis_with_types(types),
        request.query.clone(),
        request.now,
    )
}

fn validate_report(
    request: &crate::ReportRequest,
    types: Option<std::sync::Arc<crate::classify::TypeRegistry>>,
) -> Result<()> {
    if request.max_work == 0 || request.max_work > crate::MAX_PAGE_WORK {
        return Err(Error::PageWorkLimit {
            attempted: request.max_work,
            limit: crate::MAX_PAGE_WORK,
        });
    }
    let views = request.query.views.len().saturating_add(request.query.omitted_views.len());
    if views > crate::MAX_REPORT_VIEWS {
        return Err(Error::ReportViewLimit { attempted: views, limit: crate::MAX_REPORT_VIEWS });
    }
    // The same rules every other read is held to, applied to what an opened root holds: a
    // `documents` view is refused here rather than answered with zero words, because
    // nothing analyzed a file, and the refusal says an opened root runs no analyzer rather
    // than naming an option its constructor does not take.
    read_request(request, types).validate_opened().map_err(Error::InvalidRequest)
}

#[derive(Clone, Copy, Default)]
struct ReportWork {
    /// Rows a filtered report's selection walk reads before any view shapes what it kept.
    walk: u64,
    /// Rows the views read whatever a walk kept: each unfiltered view's pass, a filtered
    /// summary's one row, and a `volumes` view's passes.
    views: u64,
    /// Maintained-index rows: an unfiltered summary's, and an unfiltered extensions view's.
    maintained: u64,
}

impl ReportWork {
    /// Retained-index rows.
    fn rows(self) -> u64 {
        self.walk.saturating_add(self.views)
    }

    fn total(self) -> u64 {
        self.rows().saturating_add(self.maintained)
    }
}

/// What a report reads before its views shape anything: the passes its walk makes over
/// every entry, or the passes each unfiltered view makes, and the costs no walk's result
/// changes.
///
/// A filtered report walks once, after measuring every subtree in a pass of its own when
/// the read measures them ([`crate::query::measures_subtrees`], the condition the walk
/// itself runs on), and every view then shapes the walk's retained result. That shaping is
/// priced after the walk, from what the walk retained and before any view shapes it
/// ([`crate::query::report_in_shaped`]), not here: a view that lists a thousand matches of
/// a million entries reads the thousand. Charging each view a full pass made the walk
/// itself refuse a files listing above about 333,000 entries, or a tree with extensions
/// above 250,000, at the largest allowance.
///
/// A type mix ([`crate::query::Selection::type_mix`]) is one pass more per view whose rows
/// carry it, over every entry here and over the walk's counted files after a walk.
#[cfg(test)]
fn report_work(index: &crate::Index, query: &crate::query::Query) -> ReportWork {
    report_work_view(index.view(), query)
}

fn report_work_view(index: crate::index::IndexView<'_>, query: &crate::query::Query) -> ReportWork {
    match query.selection.filter.compile(
        crate::query::FilterEvaluationMode::Report,
        index.observes_controls(),
        index.types(),
        crate::query::NameIdentity::Portable,
    ) {
        Ok(compiled) => report_work_compiled_view(index, query, &compiled),
        Err(_) => report_work_entries_view(index, query, index.len().saturating_sub(1)),
    }
}

fn report_work_compiled_view(
    index: crate::index::IndexView<'_>,
    query: &crate::query::Query,
    compiled: &crate::query::CompiledFilter,
) -> ReportWork {
    let entries = crate::query::scope_entry_count_view(index, compiled);
    report_work_entries_view(index, query, entries)
}

fn report_work_entries_view(
    index: crate::index::IndexView<'_>,
    query: &crate::query::Query,
    entries: u64,
) -> ReportWork {
    let full_entries = index.len().saturating_sub(1);
    if query.needs_selection_walk() {
        let views = query.views.iter().fold(0_u64, |total, view| {
            let rows = match view {
                crate::query::ViewSpec::Summary => 1,
                crate::query::ViewSpec::Volumes => volumes_passes_view(index, full_entries),
                crate::query::ViewSpec::List
                | crate::query::ViewSpec::Tree
                | crate::query::ViewSpec::Types
                | crate::query::ViewSpec::Extensions
                | crate::query::ViewSpec::Families
                | crate::query::ViewSpec::Languages
                | crate::query::ViewSpec::Code
                | crate::query::ViewSpec::Documents
                | crate::query::ViewSpec::Files
                | crate::query::ViewSpec::Largest
                | crate::query::ViewSpec::Recent
                | crate::query::ViewSpec::Ages => 0,
            };
            total.saturating_add(rows)
        });
        let passes = if crate::query::measures_subtrees_view(index, query) { 2 } else { 1 };
        return ReportWork { walk: entries.saturating_mul(passes), views, maintained: 0 };
    }

    query.views.iter().fold(ReportWork::default(), |mut work, view| {
        if query.mixes_types(*view) {
            work.views = work.views.saturating_add(entries);
        }
        match view {
            crate::query::ViewSpec::Summary => {
                work.maintained = work.maintained.saturating_add(1);
            }
            crate::query::ViewSpec::Extensions => {
                if query.selection.extension_level == crate::query::ExtensionLevel::Raw {
                    work.maintained = work.maintained.saturating_add(entries);
                } else {
                    work.views = work.views.saturating_add(entries);
                }
            }
            crate::query::ViewSpec::Volumes => {
                work.views = work.views.saturating_add(volumes_passes_view(index, full_entries));
            }
            crate::query::ViewSpec::List
            | crate::query::ViewSpec::Tree
            | crate::query::ViewSpec::Types
            | crate::query::ViewSpec::Families
            | crate::query::ViewSpec::Languages
            | crate::query::ViewSpec::Code
            | crate::query::ViewSpec::Documents
            | crate::query::ViewSpec::Files
            | crate::query::ViewSpec::Largest
            | crate::query::ViewSpec::Recent
            | crate::query::ViewSpec::Ages => {
                work.views = work.views.saturating_add(entries);
            }
        }
        work
    })
}

/// What a `volumes` view reads of an index of `entries` entries: the report's own pass, to
/// count on each filesystem, and one before capacity observation over the pinned version
/// to find where the root enters each filesystem ([`observe_pinned_capacity`]).
/// A one-filesystem walk entered none but its root's, so that is found without a pass
/// ([`crate::query::volume_entries_view`]), and only the report's is charged.
fn volumes_passes_view(index: crate::index::IndexView<'_>, entries: u64) -> u64 {
    if index.scope().one_filesystem { entries } else { entries.saturating_mul(2) }
}

/// The rows of the pass [`observe_pinned_capacity`] makes on the pinned version to find
/// where the root enters each filesystem: none for a one-filesystem walk, otherwise every
/// entry. [`volumes_passes_view`] charges it to a report that answers; a report refused
/// after its walk ([`report_projection_view`]) charges this exact pass count (`fdu-5ao5`).
fn capacity_pass_view(index: crate::index::IndexView<'_>) -> u64 {
    let entries = index.len().saturating_sub(1);
    volumes_passes_view(index, entries).saturating_sub(entries)
}

fn report_rows(report: &crate::query::Report) -> u64 {
    report.sections.iter().fold(0_u64, |total, section| {
        let rows = match section {
            crate::query::Section::Tree { root, .. } => root.as_deref().map_or(0, tree_rows),
            crate::query::Section::Extensions { rows, .. } => rows.len() as u64,
            crate::query::Section::Metrics { summary, .. } => summary.rows.len() as u64,
            crate::query::Section::Code(overview) => overview.languages.len() as u64,
            crate::query::Section::Files { rows, .. } => rows.len() as u64,
            crate::query::Section::Summary(_) => 1,
            crate::query::Section::Ages(profile) => profile.bands.len() as u64,
            crate::query::Section::Volumes(volumes) => volumes.rows.len() as u64,
        };
        total.saturating_add(rows)
    })
}

fn tree_rows(root: &crate::query::TreeNode) -> u64 {
    let mut count = 0_u64;
    let mut pending = vec![root];
    while let Some(node) = pending.pop() {
        count = count.saturating_add(1);
        pending.extend(&node.children);
    }
    count
}

fn validate_count(count_cap: u64, max_work: u64) -> Result<()> {
    if count_cap == 0 || count_cap > crate::MAX_COUNT_CAP {
        return Err(Error::CountCapLimit { attempted: count_cap, limit: crate::MAX_COUNT_CAP });
    }
    if max_work == 0 || max_work > crate::MAX_PAGE_WORK {
        return Err(Error::PageWorkLimit { attempted: max_work, limit: crate::MAX_PAGE_WORK });
    }
    Ok(())
}

/// Zero-allocation ancestor-exclude tracker borrowing directly from `BTreeMap` keys.
///
/// Tracks the last verified non-excluded parent path so sibling runs, single-segment
/// descents, and ascents back to an already-cleared parent allocate nothing.
struct ParentExcludeTracker<'a> {
    last_cleared_parent: Option<&'a str>,
}

impl<'a> ParentExcludeTracker<'a> {
    const fn new() -> Self {
        Self { last_cleared_parent: None }
    }

    /// Return the shallowest strict ancestor directory of `portable` pruned by an `exclude`
    /// glob in `compiled`, or `None` when every ancestor is clear.
    fn excluded_ancestor(
        &mut self,
        compiled: &crate::query::CompiledFilter,
        portable: &'a str,
    ) -> Option<&'a str> {
        if !compiled.has_exclude_patterns() {
            return None;
        }
        let (parent, _) = portable.rsplit_once('/')?;
        if let Some(cleared) = self.last_cleared_parent {
            if parent == cleared {
                return None;
            }
            if let Some(suffix) =
                parent.strip_prefix(cleared).and_then(|rest| rest.strip_prefix('/'))
            {
                let mut end = cleared.len();
                for segment in suffix.split('/') {
                    end += 1 + segment.len();
                    let ancestor = &parent[..end];
                    if compiled.prunes_ancestor_by_exclude(Path::new(ancestor), segment) {
                        return Some(ancestor);
                    }
                }
                self.last_cleared_parent = Some(parent);
                return None;
            }
            if cleared.strip_prefix(parent).is_some_and(|rest| rest.starts_with('/')) {
                self.last_cleared_parent = Some(parent);
                return None;
            }
        }
        let mut end = 0;
        for segment in parent.split('/') {
            if end > 0 {
                end += 1;
            }
            end += segment.len();
            let ancestor = &parent[..end];
            if compiled.prunes_ancestor_by_exclude(Path::new(ancestor), segment) {
                return Some(ancestor);
            }
        }
        self.last_cleared_parent = Some(parent);
        None
    }
}

/// Whether `key` still falls inside the upper bound `upper`.
fn within_upper(key: &str, upper: &Bound<String>) -> bool {
    match upper {
        Bound::Unbounded => true,
        Bound::Excluded(bound) => key < bound.as_str(),
        Bound::Included(bound) => key <= bound.as_str(),
    }
}

/// Tight key bounds over `index.portable_entries()` derived from `compiled`'s `subtree`
/// (plus optional resumed `start`), returning `None` when the intersected range is provably
/// empty.
fn portable_entry_range(
    compiled: &crate::query::CompiledFilter,
    start: Option<&str>,
) -> Option<(Bound<String>, Bound<String>)> {
    let mut lower: Bound<String> = Bound::Unbounded;
    let mut upper: Bound<String> = Bound::Unbounded;

    let intersect_lower = |cur: &mut Bound<String>, cand: Bound<String>| {
        let replace = match (&*cur, &cand) {
            (Bound::Unbounded, _) => true,
            (Bound::Included(a) | Bound::Excluded(a), Bound::Included(b))
            | (Bound::Excluded(a), Bound::Excluded(b)) => b > a,
            (Bound::Included(a), Bound::Excluded(b)) => b >= a,
            (_, Bound::Unbounded) => false,
        };
        if replace {
            *cur = cand;
        }
    };
    let intersect_upper = |cur: &mut Bound<String>, cand: Bound<String>| {
        let replace = match (&*cur, &cand) {
            (Bound::Unbounded, _) => true,
            (Bound::Excluded(a) | Bound::Included(a), Bound::Included(b))
            | (Bound::Excluded(a), Bound::Excluded(b)) => b < a,
            (Bound::Included(a), Bound::Excluded(b)) => b <= a,
            (_, Bound::Unbounded) => false,
        };
        if replace {
            *cur = cand;
        }
    };

    if let Some(sub) = compiled.subtree_portable()
        && !sub.as_str().is_empty()
    {
        // Descendants of `sub` lie strictly in `[sub/, sub0)` because `'/' == 0x2F` and
        // `'0' == 0x30`; exact `sub` itself is handled separately when `include_self` is
        // set so sibling prefixes like `sub-old` (`'-' == 0x2D`) are never scanned.
        intersect_lower(&mut lower, Bound::Included(format!("{}/", sub.as_str())));
        intersect_upper(&mut upper, Bound::Excluded(format!("{}0", sub.as_str())));
    }
    if let Some(start) = start {
        intersect_lower(&mut lower, Bound::Included(start.to_owned()));
    }
    let empty = match (&lower, &upper) {
        (Bound::Included(lo), Bound::Included(hi)) => lo > hi,
        (Bound::Included(lo) | Bound::Excluded(lo), Bound::Excluded(hi))
        | (Bound::Excluded(lo), Bound::Included(hi)) => lo >= hi,
        _ => false,
    };
    (!empty).then_some((lower, upper))
}

/// The facts a selection sees about one entry inside an opened read: its portable identity.
///
/// Every name-shaped axis -- a glob, an exact name, an extension, a terminal suffix, an
/// ancestor name -- reads the canonical `/`-joined escaped path a page returns as
/// `portable_path`, never the native one (`fdu-8w5k`). A caller filters by what it was
/// shown, a path from a page passes back into a filter unchanged, and a native name that
/// is not UTF-8 is matched by the only spelling a caller can write.
///
/// `Path::new` over the portable string splits components on `/` on every platform, and no
/// portable component holds a separator of the platform that produced it.
///
/// Everything else a selection reads is a retained fact of the entry, so a read decides
/// admission before it builds a row: a rejected entry costs no native path, no
/// classification, and no allocation, and only an admitted one becomes a row.
fn portable_candidate<'a>(
    index: &crate::Index,
    portable: &'a crate::PortablePath,
    id: EntryId,
) -> crate::query::Candidate<'a> {
    let path = portable.as_str();
    let (kind, attrs, ignored) = index.selection_facts_of(id);
    crate::query::Candidate {
        relative: Path::new(path),
        name: path.rsplit('/').next().unwrap_or(path),
        kind,
        bytes: attrs.size,
        allocated: attrs.allocated,
        times: attrs.times(),
        ignored,
    }
}

/// A render depth of zero asks for a page that can hold nothing.
fn validate_depth(depth: crate::query::Bound) -> Result<()> {
    if depth == crate::query::Bound::Limit(0) {
        return Err(Error::TreeDepthZero);
    }
    Ok(())
}

fn validate_page(page: PageRequest) -> Result<()> {
    if page.limit == 0 || page.limit > crate::MAX_PAGE_ROWS {
        return Err(Error::PageRowLimit { attempted: page.limit, limit: crate::MAX_PAGE_ROWS });
    }
    if page.max_work == 0 || page.max_work > crate::MAX_PAGE_WORK {
        return Err(Error::PageWorkLimit { attempted: page.max_work, limit: crate::MAX_PAGE_WORK });
    }
    Ok(())
}

/// One breadth-first page of the tree below `path`.
///
/// Level order, not pre-order. Both put a parent before its children, so "parent-first"
/// never decided between them, and they emit different sequences for any tree deeper than
/// one level. Level order is what keeps a bounded page honest: a pre-order page cut at its
/// row bound can return one directory and a thousand of its descendants, leaving the
/// caller unable to tell whether the parent held two entries or two thousand. Level order
/// returns each level whole before descending, so what a bound withheld shows up as
/// missing depth rather than as hidden breadth.
#[allow(clippy::too_many_arguments)]
fn tree_projection(
    #[cfg_attr(not(test), allow(unused_variables))] opened: &OpenedIndex,
    index: &crate::Index,
    path: &Path,
    depth: crate::query::Bound,
    include_ignored: bool,
    include_ignored_from: bool,
    page: PageRequest,
    first_version: EngineVersion,
    version: EngineVersion,
    mixed_versions: bool,
    coverage: Coverage,
    start: Option<&ChildPosition>,
    work: &mut Work,
) -> (ProjectionResult, Option<ContinuationRecord>) {
    #[cfg(test)]
    opened.state.test_controls.reach(super::TestPoint::DuringTreeProjection);
    let path_work = path.components().count() as u64 + 1;
    if path_work > page.max_work {
        work.rows_visited = work.rows_visited.saturating_add(page.max_work);
        return (
            ProjectionResult::Limit(QueryLimit {
                projection: LimitedProjection::Tree,
                max_work: page.max_work,
                rows_visited: page.max_work,
            }),
            None,
        );
    }
    let directory = match index.lookup_or_known_absent(path) {
        crate::index::LookupOutcome::Present(id) => index.entry_value_at_with_ignored_from(
            id,
            path.to_path_buf(),
            portable_path(path),
            include_ignored_from,
        ),
        crate::index::LookupOutcome::KnownAbsent => {
            work.rows_visited = work.rows_visited.saturating_add(path_work);
            return (ProjectionResult::Tree(Knowledge::Absent), None);
        }
        crate::index::LookupOutcome::Unknown => {
            work.rows_visited = work.rows_visited.saturating_add(path_work);
            return (
                ProjectionResult::Tree(Knowledge::Unknown { reason: coverage_reason(coverage) }),
                None,
            );
        }
    };
    if !directory.kind.is_dir() {
        work.rows_visited = work.rows_visited.saturating_add(path_work);
        return (
            ProjectionResult::Refused(ProjectionRefusal::NotADirectory {
                path: path.to_path_buf(),
            }),
            None,
        );
    }

    // Levels below `path` that may be emitted. A parent at depth `d` produces rows at
    // `d + 1`, so parents are expanded while their own depth is under this bound.
    let max_depth = match depth {
        crate::query::Bound::All => u32::MAX,
        crate::query::Bound::Limit(limit) => u32::try_from(limit).unwrap_or(u32::MAX),
    };

    let mut rows = Vec::with_capacity(page.limit);
    let mut spent = path_work;
    let mut next: Option<ChildPosition> = None;

    // Resume where the previous page stopped, or start at the requested root. When resuming
    // across a version move (`ContinuePolicy::Resume`), the saved parent or one of its
    // ancestors may have been removed, replaced by a non-directory, or newly ignored;
    // recover to the next eligible directory within `page.max_work`. When `!mixed_versions`,
    // the tree has not changed since the continuation was minted, so skip ancestor
    // revalidation completely (`A2`).
    let initial = match start {
        None => Some((path.to_path_buf(), 0, ChildPartition::Directories, None, None)),
        Some(position) if !mixed_versions => Some((
            position.parent.clone(),
            position.depth,
            position.partition,
            position.name.clone(),
            position.next_level_first.clone(),
        )),
        Some(position) => match highest_ineligible_ancestor(
            index,
            path,
            &position.parent,
            include_ignored,
            &mut spent,
            Some(page.max_work),
        ) {
            Err(()) => {
                work.rows_visited = work.rows_visited.saturating_add(spent);
                work.maintained_index_work =
                    work.maintained_index_work.saturating_add(spent.saturating_sub(path_work));
                return (
                    ProjectionResult::Limit(QueryLimit {
                        projection: LimitedProjection::Tree,
                        max_work: page.max_work,
                        rows_visited: spent,
                    }),
                    None,
                );
            }
            Ok(None) => Some((
                position.parent.clone(),
                position.depth,
                position.partition,
                position.name.clone(),
                position.next_level_first.clone(),
            )),
            Ok(Some((bad_ancestor, bad_level))) => {
                match directory_at_depth_bounded(
                    index,
                    path,
                    position.depth,
                    Some((&bad_ancestor, bad_level)),
                    include_ignored,
                    &mut spent,
                    Some(page.max_work),
                ) {
                    StepOutcome::Found(next_parent) => Some((
                        next_parent,
                        position.depth,
                        ChildPartition::Directories,
                        None,
                        position.next_level_first.clone(),
                    )),
                    StepOutcome::BudgetExceeded => {
                        work.rows_visited = work.rows_visited.saturating_add(spent);
                        work.maintained_index_work = work
                            .maintained_index_work
                            .saturating_add(spent.saturating_sub(path_work));
                        return (
                            ProjectionResult::Limit(QueryLimit {
                                projection: LimitedProjection::Tree,
                                max_work: page.max_work,
                                rows_visited: spent,
                            }),
                            None,
                        );
                    }
                    StepOutcome::Exhausted => {
                        let deeper = position.depth.saturating_add(1);
                        if deeper >= max_depth {
                            None
                        } else if let Some(first) = position.next_level_first.as_deref() {
                            match resolve_level_start(
                                index,
                                path,
                                deeper,
                                first,
                                include_ignored,
                                &mut spent,
                                Some(page.max_work),
                            ) {
                                StepOutcome::Found(valid_first) => Some((
                                    valid_first,
                                    deeper,
                                    ChildPartition::Directories,
                                    None,
                                    None,
                                )),
                                StepOutcome::Exhausted => None,
                                StepOutcome::BudgetExceeded => {
                                    work.rows_visited = work.rows_visited.saturating_add(spent);
                                    work.maintained_index_work = work
                                        .maintained_index_work
                                        .saturating_add(spent.saturating_sub(path_work));
                                    return (
                                        ProjectionResult::Limit(QueryLimit {
                                            projection: LimitedProjection::Tree,
                                            max_work: page.max_work,
                                            rows_visited: spent,
                                        }),
                                        None,
                                    );
                                }
                            }
                        } else {
                            None
                        }
                    }
                }
            }
        },
    };

    if let Some((mut parent, mut parent_depth, mut partition, mut after, mut next_level_first)) =
        initial
    {
        'levels: while parent_depth < max_depth {
            if let Some(children) = index.portable_children(&parent) {
                for current in [ChildPartition::Directories, ChildPartition::Nondirectories] {
                    if partition == ChildPartition::Nondirectories
                        && current == ChildPartition::Directories
                    {
                        // Resumed inside the second partition; the first is already emitted.
                        continue;
                    }
                    let map = match current {
                        ChildPartition::Directories => &children.directories,
                        ChildPartition::Nondirectories => &children.nondirectories,
                    };
                    let start_name = (partition == current).then(|| after.clone()).flatten();
                    match collect_children(
                        index,
                        &parent,
                        parent_depth,
                        map,
                        current,
                        start_name.as_deref(),
                        include_ignored,
                        include_ignored_from,
                        mixed_versions,
                        page,
                        &mut rows,
                        &mut spent,
                        &mut next_level_first,
                    ) {
                        CollectOutcome::Exhausted => {}
                        CollectOutcome::Stopped(stopped) => {
                            next = Some(stopped);
                            break 'levels;
                        }
                        CollectOutcome::BudgetExceeded => {
                            work.rows_visited = work.rows_visited.saturating_add(spent);
                            work.maintained_index_work = work
                                .maintained_index_work
                                .saturating_add(spent.saturating_sub(path_work));
                            return (
                                ProjectionResult::Limit(QueryLimit {
                                    projection: LimitedProjection::Tree,
                                    max_work: page.max_work,
                                    rows_visited: spent,
                                }),
                                None,
                            );
                        }
                    }
                }
            }

            // This parent is exhausted. Take the next parent at the same depth; when that
            // level runs out, drop to the first parent of the next one. Keeping those two
            // steps distinct is what makes the traversal level order rather than pre-order.
            partition = ChildPartition::Directories;
            after = None;
            // Under `ContinuePolicy::Resume` (`mixed_versions`), bound sibling recovery
            // while `rows.is_empty()` so an empty/deleted cursor ahead of ignored siblings
            // cannot scan past `page.max_work` (`A3`, `B2`).
            let sibling_budget = (mixed_versions && rows.is_empty()).then_some(page.max_work);
            let stepped = match directory_at_depth_bounded(
                index,
                path,
                parent_depth,
                Some((&parent, parent_depth)),
                include_ignored,
                &mut spent,
                sibling_budget,
            ) {
                StepOutcome::Found(sibling) => Some((sibling, parent_depth)),
                StepOutcome::BudgetExceeded => {
                    work.rows_visited = work.rows_visited.saturating_add(spent);
                    work.maintained_index_work =
                        work.maintained_index_work.saturating_add(spent.saturating_sub(path_work));
                    return (
                        ProjectionResult::Limit(QueryLimit {
                            projection: LimitedProjection::Tree,
                            max_work: page.max_work,
                            rows_visited: spent,
                        }),
                        None,
                    );
                }
                StepOutcome::Exhausted => {
                    // The level is finished, and its first directory was noticed while it was
                    // emitted rather than searched for now. `None` means no directory was
                    // emitted at the next level, so there is no next level.
                    let deeper = parent_depth.saturating_add(1);
                    if deeper >= max_depth {
                        None
                    } else if let Some(first) = next_level_first.take() {
                        if mixed_versions {
                            match resolve_level_start(
                                index,
                                path,
                                deeper,
                                &first,
                                include_ignored,
                                &mut spent,
                                Some(page.max_work),
                            ) {
                                StepOutcome::Found(valid_first) => Some((valid_first, deeper)),
                                StepOutcome::Exhausted => None,
                                StepOutcome::BudgetExceeded => {
                                    if rows.is_empty() {
                                        work.rows_visited = work.rows_visited.saturating_add(spent);
                                        work.maintained_index_work = work
                                            .maintained_index_work
                                            .saturating_add(spent.saturating_sub(path_work));
                                        return (
                                            ProjectionResult::Limit(QueryLimit {
                                                projection: LimitedProjection::Tree,
                                                max_work: page.max_work,
                                                rows_visited: spent,
                                            }),
                                            None,
                                        );
                                    }
                                    // Rows already emitted on this page: yield them and defer
                                    // bounded successor recovery from `first` to the next page.
                                    next = Some(ChildPosition {
                                        parent: first,
                                        depth: deeper,
                                        partition: ChildPartition::Directories,
                                        name: None,
                                        next_level_first: None,
                                    });
                                    break 'levels;
                                }
                            }
                        } else {
                            Some((first, deeper))
                        }
                    } else {
                        None
                    }
                }
            };
            let Some((stepped_parent, stepped_depth)) = stepped else {
                break;
            };
            parent = stepped_parent;
            parent_depth = stepped_depth;
            // The same rule as `collect_children`: a page that has returned no row reads
            // on. Stopping here would still move the cursor, but a resumed page whose
            // first parents are empty, or hold only pruned children, came back with no
            // rows and a continuation, which a caller could read as the end.
            if spent > page.max_work && !rows.is_empty() {
                // Arrived at a parent with none of its children emitted yet, so the exact
                // resume position is the start of its first partition.
                next = Some(ChildPosition {
                    parent: parent.clone(),
                    depth: parent_depth,
                    partition: ChildPartition::Directories,
                    name: None,
                    next_level_first: next_level_first.clone(),
                });
                break;
            }
        }
    }

    work.rows_visited = work.rows_visited.saturating_add(spent);
    // The path walk that located the directory is row visiting, not maintained-index
    // work, so it is charged once above and excluded here.
    work.maintained_index_work =
        work.maintained_index_work.saturating_add(spent.saturating_sub(path_work));

    let staged = if let Some(position) = next {
        let record = ContinuationRecord {
            first_version,
            version,
            mixed_versions,
            kind: ContinuationKind::Tree {
                path: path.to_path_buf(),
                depth,
                include_ignored,
                include_ignored_from,
                next: position,
            },
        };
        if let Err(refusal) = record.validate_retained_bytes() {
            // The work was done and stays charged; the rows are not returned.
            return (ProjectionResult::Refused(refusal), None);
        }
        Some(record)
    } else {
        None
    };
    // Plus one: a tree page returns the directory itself beside its rows, and a caller
    // counting what it received counts that too.
    work.rows_returned = work
        .rows_returned
        .saturating_add(u64::try_from(rows.len()).unwrap_or(u64::MAX).saturating_add(1));

    (
        ProjectionResult::Tree(Knowledge::Present(TreePage {
            complete: directory.children_complete.unwrap_or(false),
            directory,
            rows,
            next: None,
            first_version,
            page_version: version,
            mixed_versions,
        })),
        staged,
    )
}

#[allow(clippy::too_many_arguments)]
fn flat_projection(
    index: &crate::Index,
    filter: &crate::query::Filter,
    shape: crate::RowShape,
    page: PageRequest,
    first_version: EngineVersion,
    version: EngineVersion,
    mixed_versions: bool,
    start: Option<&str>,
    work: &mut Work,
) -> Result<(ProjectionResult, Option<ContinuationRecord>)> {
    let compiled = filter.compile(
        crate::query::FilterEvaluationMode::EntryOwn,
        true,
        index.types(),
        crate::query::NameIdentity::Portable,
    )?;
    if let Some(sub) = compiled.subtree_native()
        && !sub.as_os_str().is_empty()
        && index.lookup(sub).and_then(|id| index.kind_of(id)) != Some(crate::EntryKind::Dir)
    {
        return Ok((
            ProjectionResult::Flat(crate::FlatPage {
                rows: Vec::new(),
                next: None,
                first_version,
                page_version: version,
                mixed_versions,
            }),
            None,
        ));
    }
    let entries = index.portable_entries();
    let mut rows = Vec::with_capacity(page.limit);
    let mut spent = 0_u64;
    let mut next = None;
    let mut tracker = ParentExcludeTracker::new();
    let registry = index.types();
    if compiled.subtree_include_self()
        && let Some(sub) = compiled.subtree_portable()
        && !sub.as_str().is_empty()
        && start.is_none_or(|cursor| cursor <= sub.as_str())
        && let Some((portable, id)) = entries.get_key_value(sub.as_str())
    {
        spent = spent.saturating_add(1);
        if spent > page.max_work {
            work.rows_visited = work.rows_visited.saturating_add(page.max_work);
            work.maintained_index_work = work.maintained_index_work.saturating_add(page.max_work);
            return Ok((
                ProjectionResult::Limit(QueryLimit {
                    projection: LimitedProjection::Flat,
                    max_work: page.max_work,
                    rows_visited: page.max_work,
                }),
                None,
            ));
        }
        if tracker.excluded_ancestor(&compiled, portable.as_str()).is_none()
            && compiled.admits_with_native_name(
                &portable_candidate(index, portable, *id),
                index.name_of(*id),
                registry,
            )
        {
            let native = index.path_of(*id).unwrap_or_default();
            let mut row = index.entry_value_at_with_ignored_from(
                *id,
                native,
                portable.clone(),
                shape.includes_ignored_from(),
            );
            if !shape.is_full() {
                row.rollup = None;
                row.children_complete = None;
            }
            rows.push(row);
        }
    }
    if let Some((mut lower, upper)) = portable_entry_range(&compiled, start) {
        let mut skip_to: Option<String> = None;
        'scan: loop {
            if let Some(seek) = skip_to.take() {
                if !within_upper(&seek, &upper) {
                    break;
                }
                lower = Bound::Included(seek);
            }
            let range_lower = match &lower {
                Bound::Included(s) => Bound::Included(s.as_str()),
                Bound::Excluded(s) => Bound::Excluded(s.as_str()),
                Bound::Unbounded => Bound::Unbounded,
            };
            let range_upper = match &upper {
                Bound::Included(s) => Bound::Included(s.as_str()),
                Bound::Excluded(s) => Bound::Excluded(s.as_str()),
                Bound::Unbounded => Bound::Unbounded,
            };
            for (portable, id) in entries.range::<str, _>((range_lower, range_upper)) {
                if rows.len() == page.limit {
                    next = Some(portable.clone());
                    break 'scan;
                }
                spent = spent.saturating_add(1);
                if spent > page.max_work {
                    work.rows_visited = work.rows_visited.saturating_add(page.max_work);
                    work.maintained_index_work =
                        work.maintained_index_work.saturating_add(page.max_work);
                    return Ok((
                        ProjectionResult::Limit(QueryLimit {
                            projection: LimitedProjection::Flat,
                            max_work: page.max_work,
                            rows_visited: page.max_work,
                        }),
                        None,
                    ));
                }
                if let Some(excluded_dir) = tracker.excluded_ancestor(&compiled, portable.as_str())
                {
                    skip_to = Some(format!("{excluded_dir}0"));
                    continue 'scan;
                }
                let native_name = index.name_of(*id);
                if !compiled.admits_with_native_name(
                    &portable_candidate(index, portable, *id),
                    native_name,
                    registry,
                ) {
                    continue;
                }
                let native = index.path_of(*id).unwrap_or_default();
                let mut row = index.entry_value_at_with_ignored_from(
                    *id,
                    native,
                    portable.clone(),
                    shape.includes_ignored_from(),
                );
                if !shape.is_full() {
                    row.rollup = None;
                    row.children_complete = None;
                }
                rows.push(row);
            }
            break;
        }
    }

    work.rows_visited = work.rows_visited.saturating_add(spent);
    work.maintained_index_work = work.maintained_index_work.saturating_add(spent);
    let staged = if let Some(next) = next {
        let record = ContinuationRecord {
            first_version,
            version,
            mixed_versions,
            kind: ContinuationKind::Flat { filter: Box::new(filter.clone()), shape, next },
        };
        if let Err(refusal) = record.validate_retained_bytes() {
            return Ok((ProjectionResult::Refused(refusal), None));
        }
        Some(record)
    } else {
        None
    };
    work.rows_returned =
        work.rows_returned.saturating_add(u64::try_from(rows.len()).unwrap_or(u64::MAX));
    Ok((
        ProjectionResult::Flat(crate::FlatPage {
            rows,
            next: None,
            first_version,
            page_version: version,
            mixed_versions,
        }),
        staged,
    ))
}

fn aggregate_projection(
    index: &crate::Index,
    filter: &crate::query::Filter,
    count_cap: u64,
    max_work: u64,
    work: &mut Work,
) -> Result<ProjectionResult> {
    let compiled = filter.compile(
        crate::query::FilterEvaluationMode::EntryOwn,
        true,
        index.types(),
        crate::query::NameIdentity::Portable,
    )?;
    if compiled.is_unfiltered() {
        work.maintained_index_work = work.maintained_index_work.saturating_add(1);
        work.rows_returned = work.rows_returned.saturating_add(1);
        let count = u64::try_from(index.portable_entries().len()).unwrap_or(u64::MAX);
        return Ok(ProjectionResult::Aggregate(crate::CountResult::Exact(count)));
    }
    if let Some(sub) = compiled.subtree_native()
        && !sub.as_os_str().is_empty()
        && index.lookup(sub).and_then(|id| index.kind_of(id)) != Some(crate::EntryKind::Dir)
    {
        work.rows_returned = work.rows_returned.saturating_add(1);
        return Ok(ProjectionResult::Aggregate(crate::CountResult::Exact(0)));
    }
    let mut spent = 0_u64;
    let mut matches = 0_u64;
    let mut tracker = ParentExcludeTracker::new();
    let registry = index.types();
    let entries = index.portable_entries();
    if compiled.subtree_include_self()
        && let Some(sub) = compiled.subtree_portable()
        && !sub.as_str().is_empty()
        && let Some((portable, id)) = entries.get_key_value(sub.as_str())
    {
        spent = spent.saturating_add(1);
        if spent > max_work {
            work.rows_visited = work.rows_visited.saturating_add(max_work);
            work.maintained_index_work = work.maintained_index_work.saturating_add(max_work);
            return Ok(ProjectionResult::Limit(QueryLimit {
                projection: LimitedProjection::Aggregate,
                max_work,
                rows_visited: max_work,
            }));
        }
        if tracker.excluded_ancestor(&compiled, portable.as_str()).is_none()
            && compiled.admits_with_native_name(
                &portable_candidate(index, portable, *id),
                index.name_of(*id),
                registry,
            )
        {
            if matches == count_cap {
                work.rows_visited = work.rows_visited.saturating_add(spent);
                work.maintained_index_work = work.maintained_index_work.saturating_add(spent);
                work.rows_returned = work.rows_returned.saturating_add(1);
                return Ok(ProjectionResult::Aggregate(crate::CountResult::AtLeast(count_cap)));
            }
            matches = matches.saturating_add(1);
        }
    }
    if let Some((mut lower, upper)) = portable_entry_range(&compiled, None) {
        let mut skip_to: Option<String> = None;
        'scan: loop {
            if let Some(seek) = skip_to.take() {
                if !within_upper(&seek, &upper) {
                    break;
                }
                lower = Bound::Included(seek);
            }
            let range_lower = match &lower {
                Bound::Included(s) => Bound::Included(s.as_str()),
                Bound::Excluded(s) => Bound::Excluded(s.as_str()),
                Bound::Unbounded => Bound::Unbounded,
            };
            let range_upper = match &upper {
                Bound::Included(s) => Bound::Included(s.as_str()),
                Bound::Excluded(s) => Bound::Excluded(s.as_str()),
                Bound::Unbounded => Bound::Unbounded,
            };
            for (portable, id) in entries.range::<str, _>((range_lower, range_upper)) {
                spent = spent.saturating_add(1);
                if spent > max_work {
                    work.rows_visited = work.rows_visited.saturating_add(max_work);
                    work.maintained_index_work =
                        work.maintained_index_work.saturating_add(max_work);
                    return Ok(ProjectionResult::Limit(QueryLimit {
                        projection: LimitedProjection::Aggregate,
                        max_work,
                        rows_visited: max_work,
                    }));
                }
                if let Some(excluded_dir) = tracker.excluded_ancestor(&compiled, portable.as_str())
                {
                    skip_to = Some(format!("{excluded_dir}0"));
                    continue 'scan;
                }
                let native_name = index.name_of(*id);
                if !compiled.admits_with_native_name(
                    &portable_candidate(index, portable, *id),
                    native_name,
                    registry,
                ) {
                    continue;
                }
                if matches == count_cap {
                    work.rows_visited = work.rows_visited.saturating_add(spent);
                    work.maintained_index_work = work.maintained_index_work.saturating_add(spent);
                    work.rows_returned = work.rows_returned.saturating_add(1);
                    return Ok(ProjectionResult::Aggregate(crate::CountResult::AtLeast(count_cap)));
                }
                matches = matches.saturating_add(1);
            }
            break;
        }
    }
    work.rows_visited = work.rows_visited.saturating_add(spent);
    work.maintained_index_work = work.maintained_index_work.saturating_add(spent);
    work.rows_returned = work.rows_returned.saturating_add(1);
    Ok(ProjectionResult::Aggregate(crate::CountResult::Exact(matches)))
}

enum CollectOutcome {
    Exhausted,
    Stopped(ChildPosition),
    BudgetExceeded,
}

/// Emit one parent's children into `rows`, stopping at the page's row or work bound.
///
/// Returns where to resume when a bound stopped it, `BudgetExceeded` when `mixed_versions`
/// successor scanning hits `page.max_work` before emitting any row (`B2`), or `Exhausted`
/// when the partition finished.
#[allow(clippy::too_many_arguments)]
fn collect_children(
    index: &crate::Index,
    parent: &Path,
    depth: u32,
    children: &BTreeMap<String, EntryId>,
    partition: ChildPartition,
    start: Option<&str>,
    include_ignored: bool,
    include_ignored_from: bool,
    mixed_versions: bool,
    page: PageRequest,
    rows: &mut Vec<crate::EntryValue>,
    spent: &mut u64,
    next_level_first: &mut Option<PathBuf>,
) -> CollectOutcome {
    // Child names, not portable paths: one component, no separators, already relative to
    // `parent`. Keeping them `String` is what orders this map by canonical bytes, which is
    // also what puts uppercase before lowercase without a rule saying so.
    let iterator: Box<dyn Iterator<Item = (&String, &EntryId)> + '_> = match start {
        Some(start) => Box::new(children.range(start.to_string()..)),
        None => Box::new(children.iter()),
    };
    for (name, id) in iterator {
        // Under `ContinuePolicy::Resume` (`mixed_versions`), enforce `page.max_work` before
        // advancing past it while `rows.is_empty()` so skipping pruned children cannot
        // exceed `max_work` before a downstream `QueryLimit` refusal (`B2`).
        if mixed_versions && rows.is_empty() && *spent >= page.max_work {
            return CollectOutcome::BudgetExceeded;
        }
        *spent = spent.saturating_add(1);
        // A budget says where to stop, not whether to start. `spent` begins at the cost of
        // walking to this directory, so a budget close to that walk is already gone before
        // the first child is looked at -- and stopping there returns no rows and a cursor
        // pointing at the child that was about to be read, which the next page reproduces
        // exactly. Requiring a row first makes every page either move or end.
        if (*spent > page.max_work && !rows.is_empty()) || rows.len() == page.limit {
            return CollectOutcome::Stopped(ChildPosition {
                parent: parent.to_path_buf(),
                depth,
                partition,
                name: Some(name.clone()),
                next_level_first: next_level_first.clone(),
            });
        }
        // The arena owns the native path. Joining the child *name* here would join an
        // escaped component onto a native parent, and the row's portable form would then
        // be derived from an already-escaped string and escaped a second time — `x%FF`
        // became `x%25FF`. These names are portable by construction, so they are for
        // ordering and resumption, never for addressing.
        // An opened root always observes control state; see `Index::opened_is_ignored`.
        if !include_ignored && index.opened_is_ignored(*id) {
            continue;
        }
        let path = index.path_of(*id).unwrap_or_else(|| parent.join(name));
        // Noticed in passing, not searched for: this row is a directory one level down,
        // and the first such row is that level's first parent. Recorded before the push
        // so the same pruning rule that decides the row decides the descent.
        if partition == ChildPartition::Directories && next_level_first.is_none() {
            *next_level_first = Some(path.clone());
        }
        let portable = portable_path(&path);
        rows.push(index.entry_value_at_with_ignored_from(
            *id,
            path,
            portable,
            include_ignored_from,
        ));
    }
    CollectOutcome::Exhausted
}

enum StepOutcome {
    Found(PathBuf),
    Exhausted,
    BudgetExceeded,
}

/// Find the highest directory on `candidate`'s chain strictly below `root` that is no longer
/// an eligible directory (missing, replaced by a non-directory, or newly ignored when
/// `!include_ignored`).
///
/// Walks child-by-child from `index.lookup(root)` in `O(d)` rather than re-walking from
/// `EntryId::ROOT` per level (`A2`). Returns `Ok(None)` when `candidate` and every ancestor
/// below `root` remain eligible, `Ok(Some((path, level)))` for the shallowest ineligible
/// ancestor, or `Err(())` if `max_work` is exhausted during validation.
fn highest_ineligible_ancestor(
    index: &crate::Index,
    root: &Path,
    candidate: &Path,
    include_ignored: bool,
    spent: &mut u64,
    max_work: Option<u64>,
) -> std::result::Result<Option<(PathBuf, u32)>, ()> {
    let Ok(relative) = candidate.strip_prefix(root) else {
        return Ok(Some((candidate.to_path_buf(), 1)));
    };
    let Some(mut current_id) = index.lookup(root) else {
        return Ok(Some((root.to_path_buf(), 0)));
    };
    let mut current = root.to_path_buf();
    let mut level = 0_u32;
    for component in relative.components() {
        let Component::Normal(name) = component else { continue };
        if max_work.is_some_and(|limit| *spent >= limit) {
            return Err(());
        }
        *spent = spent.saturating_add(1);
        level = level.saturating_add(1);
        current.push(name);
        let eligible = index.child_of(current_id, name).is_some_and(|id| {
            current_id = id;
            index.kind_of(id) == Some(crate::EntryKind::Dir)
                && (include_ignored || !index.opened_is_ignored(id))
        });
        if !eligible {
            return Ok(Some((current, level)));
        }
    }
    Ok(None)
}

/// Validate a saved `next_level_first` directory at `depth`, or recover the next eligible
/// directory strictly following it at `depth` within `max_work`.
fn resolve_level_start(
    index: &crate::Index,
    root: &Path,
    depth: u32,
    first: &Path,
    include_ignored: bool,
    spent: &mut u64,
    max_work: Option<u64>,
) -> StepOutcome {
    match highest_ineligible_ancestor(index, root, first, include_ignored, spent, max_work) {
        Err(()) => StepOutcome::BudgetExceeded,
        Ok(None) => StepOutcome::Found(first.to_path_buf()),
        Ok(Some((bad_ancestor, bad_level))) => directory_at_depth_bounded(
            index,
            root,
            depth,
            Some((&bad_ancestor, bad_level)),
            include_ignored,
            spent,
            max_work,
        ),
    }
}

/// The first directory child of `parent` strictly after `after`, skipping pruned subtrees.
fn first_directory_child_bounded(
    index: &crate::Index,
    parent: &Path,
    after: Option<&str>,
    include_ignored: bool,
    spent: &mut u64,
    max_work: Option<u64>,
) -> StepOutcome {
    let Some(children) = index.portable_children(parent) else {
        return StepOutcome::Exhausted;
    };
    // `Bound::Excluded(after)` strictly follows `after` whether `after` is still retained
    // or was removed between pages under `ContinuePolicy::Resume` (whereas `.range(after..).skip(1)`
    // would skip the successor whenever `after` disappeared).
    let iterator: Box<dyn Iterator<Item = (&String, &EntryId)> + '_> = match after {
        Some(after) => Box::new(
            children.directories.range::<str, _>((Bound::Excluded(after), Bound::Unbounded)),
        ),
        None => Box::new(children.directories.iter()),
    };
    for (name, id) in iterator {
        if max_work.is_some_and(|limit| *spent >= limit) {
            return StepOutcome::BudgetExceeded;
        }
        *spent = spent.saturating_add(1);
        if !include_ignored && index.opened_is_ignored(*id) {
            // Pruning the subtree, not the row: an excluded directory is never expanded,
            // so none of its descendants can reach a later level either. Check before
            // materializing `index.path_of(*id)` (`C5`).
            continue;
        }
        let path = index.path_of(*id).unwrap_or_else(|| parent.join(name));
        return StepOutcome::Found(path);
    }
    StepOutcome::Exhausted
}

/// A directory at exactly `depth` below `root`, in breadth-first order, optionally bounded
/// by `max_work` when recovering from a mutated continuation cursor.
///
/// Precondition: every strict ancestor of `after` strictly below `root` is an eligible
/// directory (guaranteed by `highest_ineligible_ancestor` on recovery paths and by the
/// active read guard on sibling advances, avoiding redundant `O(d²)` checks, `A2`).
fn directory_at_depth_bounded(
    index: &crate::Index,
    root: &Path,
    depth: u32,
    after: Option<(&Path, u32)>,
    include_ignored: bool,
    spent: &mut u64,
    max_work: Option<u64>,
) -> StepOutcome {
    if depth == 0 {
        // Only the requested root sits at depth zero, so there is never a next one.
        return if after.is_none() {
            StepOutcome::Found(root.to_path_buf())
        } else {
            StepOutcome::Exhausted
        };
    }

    // `parent` sits at `level`; the search is for its next directory child after `name`.
    let (mut parent, mut name, mut level) = match after {
        Some((_, 0)) => return StepOutcome::Exhausted,
        Some((previous, previous_depth)) => {
            let Some(prev_parent) = previous.parent() else {
                return StepOutcome::Exhausted;
            };
            let Some(prev_name) = previous.file_name() else {
                return StepOutcome::Exhausted;
            };
            (
                prev_parent.to_path_buf(),
                Some(crate::opened::read::portable_component(prev_name)),
                previous_depth - 1,
            )
        }
        None => (root.to_path_buf(), None, 0),
    };

    loop {
        match first_directory_child_bounded(
            index,
            &parent,
            name.as_deref(),
            include_ignored,
            spent,
            max_work,
        ) {
            StepOutcome::Found(found) => {
                if level + 1 == depth {
                    return StepOutcome::Found(found);
                }
                // Not deep enough yet: continue from the first directory below this one.
                parent = found;
                name = None;
                level += 1;
            }
            StepOutcome::Exhausted => {
                // This parent holds no more directories, so continue after it, one level up.
                if level == 0 {
                    return StepOutcome::Exhausted;
                }
                let Some(parent_name) = parent.file_name() else {
                    return StepOutcome::Exhausted;
                };
                let Some(grandparent) = parent.parent() else {
                    return StepOutcome::Exhausted;
                };
                name = Some(crate::opened::read::portable_component(parent_name));
                parent = grandparent.to_path_buf();
                level -= 1;
            }
            StepOutcome::BudgetExceeded => return StepOutcome::BudgetExceeded,
        }
    }
}

/// A directory at exactly `depth` below `root`, in breadth-first order.
///
/// With `after`, the next one strictly following it; without, the first at that depth.
///
/// This is the whole of the traversal's state management, and it is why the cursor holds
/// one frame rather than a stack. Enumerating a level means walking the level above it,
/// which means walking the level above that — but the ancestor chain of a path already
/// *is* that walk, recoverable by splitting the path. So resuming costs one child-map
/// lookup per level instead of a rescan of everything already emitted, and nothing
/// unbounded is retained: the frontier, which is every directory one level up, would be
/// unbounded in directory width and could never fit a bounded continuation record.
///
/// The walk down and back up that chain is a loop, not recursion. Each ascent used to be a
/// call per level, so finding that a level had ended took stack in proportion to how deep
/// the tree was: bounded by `PATH_MAX` on POSIX, but around sixteen thousand levels under
/// Windows extended paths.
#[cfg(test)]
fn directory_at_depth(
    index: &crate::Index,
    root: &Path,
    depth: u32,
    after: Option<&Path>,
    include_ignored: bool,
    spent: &mut u64,
) -> Option<PathBuf> {
    match directory_at_depth_bounded(
        index,
        root,
        depth,
        after.map(|path| (path, depth)),
        include_ignored,
        spent,
        None,
    ) {
        StepOutcome::Found(path) => Some(path),
        StepOutcome::Exhausted | StepOutcome::BudgetExceeded => None,
    }
}

fn charge_path(work: &mut Work, path: &Path) {
    work.rows_visited = work.rows_visited.saturating_add(path.components().count() as u64 + 1);
}

fn coverage_reason(coverage: Coverage) -> CoverageReason {
    match coverage {
        Coverage::Partial(reason) => reason,
        Coverage::Complete => CoverageReason::Building,
    }
}

pub(crate) use crate::path_identity::{portable_component, portable_path, push_component};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn directory_reports_charge_measurement_before_returning_exact_results() {
        let mut index = crate::Index::new("/root");
        index.apply_ok(&crate::Observation::new(vec![
            crate::Op::Upsert {
                path: "env".into(),
                kind: crate::EntryKind::Dir,
                attrs: crate::Attrs::default(),
            },
            crate::Op::Upsert {
                path: "env/file".into(),
                kind: crate::EntryKind::File,
                attrs: crate::Attrs { size: 50, allocated: 512, ..crate::Attrs::default() },
            },
        ]));
        let query = crate::query::Query {
            views: vec![crate::query::ViewSpec::List],
            format: crate::report_format::Format::Paths,
            selection: crate::query::Selection {
                filter: crate::query::Filter {
                    kinds: vec![crate::EntryKind::Dir],
                    ..crate::query::Selection::default().filter
                },
                ..crate::query::Selection::default()
            },
            ..crate::query::Query::default()
        };
        // Pinned, not merely bracketed: asserting only that `charge - 1` is refused and
        // `charge` accepted would pass under any pricing formula at all. A directory
        // selection over two entries walks them twice, the measurement and the selection;
        // the list then shapes the one directory the walk kept, priced once the walk has
        // run and before the list shapes it.
        let walk = report_work(&index, &query).total();
        assert_eq!(walk, 2 * 2, "two passes over two entries, before any view shapes");
        let state = crate::IndexState {
            phase: crate::LifecyclePhase::Ready,
            coverage: crate::Coverage::Complete,
            freshness: crate::Freshness::Fresh,
            source: crate::Source::Scanned,
            observation: crate::ObservationState::Disabled,
            progress: crate::DiscoveryProgress::default(),
            issues: crate::IssueSummary::default(),
        };
        let read = |max_work: u64| {
            let request =
                crate::ReportRequest { query: query.clone(), now: std::time::UNIX_EPOCH, max_work };
            let mut work = Work::default();
            let result =
                report_projection(&index, &request, state, None, &mut work).expect("bounded read");
            (result, work.rows_visited)
        };

        // Below the walk: refused on the prediction, and nothing was read.
        let (refused, visited) = read(walk - 1);
        assert!(
            matches!(refused, ProjectionResult::Limit(QueryLimit { rows_visited: 0, .. })),
            "{refused:?}"
        );
        assert_eq!(visited, 0, "a predicted refusal reads no row");

        // The walk fits, and the one row it retained is more than the allowance leaves: the
        // read is refused before the list shapes it, having read the walk and nothing else,
        // so the refusal never claims more than the allowance (review B1 on #224).
        let (over, visited) = read(walk);
        assert!(
            matches!(over, ProjectionResult::Limit(QueryLimit { rows_visited: 4, .. })),
            "{over:?}"
        );
        assert_eq!(visited, walk, "the walk, and no view's shaping");

        // Room for the walk and its one shaped row: the exact answer, charged as read.
        let (answer, visited) = read(walk + 1);
        let ProjectionResult::Report(report) = answer else { panic!("report: {answer:?}") };
        assert_eq!(visited, walk + 1, "the walk, and the one directory the list shaped");
        let crate::query::Section::Files { rows, .. } = &report.sections[0] else { panic!("flat") };
        assert_eq!((rows.len(), rows[0].bytes, rows[0].files), (1, 50, Some(1)));
    }

    /// A view is charged the rows it shapes, so its cost follows what the selection kept:
    /// a listing of one match among many costs one row beyond the walk, and adding views
    /// over the same walk adds what each of them reads, not another pass each.
    #[test]
    fn a_filtered_report_is_charged_its_walk_and_the_rows_its_views_shape() {
        const FILES: u64 = 64;
        let mut index = crate::Index::new("/root");
        index.apply_ok(&crate::Observation::new(
            (0..FILES)
                .map(|number| crate::Op::Upsert {
                    path: format!("file-{number:02}.{}", if number == 0 { "rs" } else { "txt" })
                        .into(),
                    kind: crate::EntryKind::File,
                    attrs: crate::Attrs { size: number + 1, ..crate::Attrs::default() },
                })
                .collect(),
        ));
        let state = crate::IndexState {
            phase: crate::LifecyclePhase::Ready,
            coverage: crate::Coverage::Complete,
            freshness: crate::Freshness::Fresh,
            source: crate::Source::Scanned,
            observation: crate::ObservationState::Disabled,
            progress: crate::DiscoveryProgress::default(),
            issues: crate::IssueSummary::default(),
        };
        let visited = |views: Vec<crate::query::ViewSpec>| {
            let request = crate::ReportRequest {
                query: crate::query::Query {
                    views,
                    selection: crate::query::Selection {
                        filter: crate::query::Filter {
                            kinds: vec![crate::EntryKind::File],
                            include: vec![crate::query::Pattern::parse("*.rs").expect("glob")],
                            ..crate::query::Selection::default().filter
                        },
                        ..crate::query::Selection::default()
                    },
                    ..crate::query::Query::default()
                },
                now: std::time::UNIX_EPOCH,
                max_work: crate::MAX_PAGE_WORK,
            };
            let mut work = Work::default();
            let result =
                report_projection(&index, &request, state, None, &mut work).expect("report");
            assert!(matches!(result, ProjectionResult::Report(_)), "{result:?}");
            work.rows_visited
        };
        // One pass over the files, for a files-only selection; the one match is one row.
        assert_eq!(visited(vec![crate::query::ViewSpec::Files]), FILES + 1);
        // Two views shape the same walk: one row each, and one extension bucket.
        assert_eq!(
            visited(vec![crate::query::ViewSpec::Files, crate::query::ViewSpec::Extensions]),
            FILES + 1 + 1
        );
    }

    /// An index holding `entries`, each a path and either a regular file's size, apparent
    /// and allocated alike, or `None` for a directory, which precedes its contents.
    fn index_of(entries: &[(String, Option<u64>)]) -> crate::Index {
        let mut index = crate::Index::new("/root");
        index.apply_ok(&crate::Observation::new(
            entries
                .iter()
                .map(|(path, size)| crate::Op::Upsert {
                    path: path.into(),
                    kind: if size.is_some() {
                        crate::EntryKind::File
                    } else {
                        crate::EntryKind::Dir
                    },
                    attrs: crate::Attrs {
                        size: size.unwrap_or(0),
                        allocated: size.unwrap_or(0),
                        ..crate::Attrs::default()
                    },
                })
                .collect(),
        ));
        index
    }

    /// One report projection of `query` over `index` at `max_work`: what it returned, and
    /// the rows its work recorded visiting.
    fn read_report(
        index: &crate::Index,
        query: &crate::query::Query,
        max_work: u64,
    ) -> (ProjectionResult, u64) {
        let request =
            crate::ReportRequest { query: query.clone(), now: std::time::UNIX_EPOCH, max_work };
        let mut work = Work::default();
        let result =
            report_projection(index, &request, crate::IndexState::default(), None, &mut work)
                .expect("a bounded report");
        (result, work.rows_visited)
    }

    /// A files-only selection, optionally narrowed to names matching `include`, shown in
    /// `views`.
    fn files_query(
        views: Vec<crate::query::ViewSpec>,
        include: Option<&str>,
    ) -> crate::query::Query {
        crate::query::Query {
            views,
            selection: crate::query::Selection {
                filter: crate::query::Filter {
                    kinds: vec![crate::EntryKind::File],
                    include: include
                        .map(|glob| crate::query::Pattern::parse(glob).expect("glob"))
                        .into_iter()
                        .collect(),
                    ..crate::query::Selection::default().filter
                },
                ..crate::query::Selection::default()
            },
            ..crate::query::Query::default()
        }
    }

    /// No filtered report reads past its allowance (review B1 on #224).
    ///
    /// What the views shape is priced from what the walk retained before any of them
    /// shapes it, so every allowance short of the charge is refused having read at most the
    /// walk, and the first that covers it answers, charged exactly that. Over 64 matches,
    /// eight views once read all 514 of their rows at an allowance of 64, built every
    /// section, and then refused.
    #[test]
    fn no_filtered_report_reads_past_its_allowance() {
        const FILES: u64 = 64;
        let index = index_of(
            &(0..FILES)
                .map(|number| {
                    let extension = if number % 2 == 0 { "rs" } else { "txt" };
                    (format!("file-{number:02}.{extension}"), Some(number + 1))
                })
                .collect::<Vec<_>>(),
        );
        let query = files_query(
            vec![
                crate::query::ViewSpec::Files,
                crate::query::ViewSpec::Largest,
                crate::query::ViewSpec::Recent,
                crate::query::ViewSpec::Ages,
                crate::query::ViewSpec::Types,
                crate::query::ViewSpec::Families,
                crate::query::ViewSpec::Languages,
                crate::query::ViewSpec::Extensions,
            ],
            None,
        );
        // One pass for a files-only walk; seven views each read the 64 matches, and
        // extensions reads its two buckets.
        let charge = FILES + 7 * FILES + 2;
        for max_work in 1..=charge + 1 {
            let (result, visited) = read_report(&index, &query, max_work);
            assert!(visited <= max_work, "max_work {max_work}: visited {visited}");
            match result {
                ProjectionResult::Limit(limit) => {
                    assert!(max_work < charge, "max_work {max_work} covers the charge");
                    assert_eq!(limit.rows_visited, visited, "the refusal says what was read");
                    // Short of the walk nothing is read; from there, the walk alone.
                    let walk = if max_work < FILES { 0 } else { FILES };
                    assert_eq!(visited, walk, "max_work {max_work}");
                }
                ProjectionResult::Report(_) => {
                    assert!(max_work >= charge, "max_work {max_work} is short of the charge");
                    assert_eq!(visited, charge, "max_work {max_work}");
                }
                other => panic!("max_work {max_work}: {other:?}"),
            }
        }
    }

    /// A walked tree is admitted on the children it can reach and charged the children it
    /// examined (review B2 on #224).
    ///
    /// The tree examines every child of each directory it expands, matched or not, so one
    /// match in a wide directory costs the directory's width; and each entry is one
    /// directory's child, so no tree examines more than the one pass every view was charged
    /// before. A share threshold that passes over a directory leaves its children
    /// unexamined, so the charge can be less than the reach the read was admitted on.
    #[test]
    fn a_walked_tree_is_charged_the_children_it_examines() {
        let tree = |include: Option<&str>| files_query(vec![crate::query::ViewSpec::Tree], include);

        // 64 files at the root: a pass for the walk, and the root's 64 children.
        let flat = index_of(
            &(0..64_u64).map(|number| (format!("file-{number:02}"), Some(1))).collect::<Vec<_>>(),
        );
        let (refused, visited) = read_report(&flat, &tree(None), 127);
        assert!(
            matches!(refused, ProjectionResult::Limit(QueryLimit { rows_visited: 64, .. })),
            "{refused:?}"
        );
        assert_eq!(visited, 64, "the walk, and no view's shaping");
        let (answer, visited) = read_report(&flat, &tree(None), 128);
        assert!(matches!(answer, ProjectionResult::Report(_)), "{answer:?}");
        assert_eq!(visited, 64 + 64, "the walk, and the root's children");

        // One match among 64 files in one directory: a walk over its 65 entries, then the
        // root's one child and all 64 of the directory's, the 63 it passes over included.
        let mut entries = vec![("wide".to_owned(), None), ("wide/match.rs".to_owned(), Some(1))];
        entries.extend((0..63_u64).map(|number| (format!("wide/file-{number:02}.txt"), Some(1))));
        let wide = index_of(&entries);
        let (answer, visited) = read_report(&wide, &tree(Some("*.rs")), crate::MAX_PAGE_WORK);
        let ProjectionResult::Report(report) = answer else { panic!("report: {answer:?}") };
        assert_eq!(visited, 65 + 1 + 64, "the walk, the root's child, and the directory's");
        let crate::query::Section::Tree { root: Some(root), .. } = &report.sections[0] else {
            panic!("tree: {:?}", report.sections[0]);
        };
        assert_eq!(root.children[0].children[0].name, "match.rs");

        // `small` holds ten matches too small to reach the default 1% share, so the tree
        // passes over it without examining them: admitted on its reach, the root's two
        // children, `big`'s one, and `small`'s ten, and charged the three it examined.
        let mut entries = vec![
            ("big".to_owned(), None),
            ("big/large.rs".to_owned(), Some(10_000)),
            ("small".to_owned(), None),
        ];
        entries.extend((0..10_u64).map(|number| (format!("small/tiny-{number}.rs"), Some(1))));
        let shared = index_of(&entries);
        let (walk, reach, examined) = (13, 2 + 1 + 10, 2 + 1);
        let (refused, visited) = read_report(&shared, &tree(None), walk + reach - 1);
        assert!(
            matches!(refused, ProjectionResult::Limit(QueryLimit { rows_visited: 13, .. })),
            "{refused:?}"
        );
        assert_eq!(visited, walk);
        let (answer, visited) = read_report(&shared, &tree(None), walk + reach);
        assert!(matches!(answer, ProjectionResult::Report(_)), "{answer:?}");
        assert_eq!(visited, walk + examined, "charged what it examined, not its reach");
    }

    /// A walked tree over an index that may hold an unlisted subtree measures every subtree
    /// before its walk, for its rows' completeness, even when the selection admits files
    /// only, and that pass is charged as the walk runs it (review B3 on #224).
    #[test]
    fn a_walked_tree_over_a_partial_index_is_charged_its_measurement_pass() {
        let mut index = index_of(&[("one.rs".to_owned(), Some(1)), ("two.rs".to_owned(), Some(1))]);
        let tree = files_query(vec![crate::query::ViewSpec::Tree], None);
        let flat = files_query(vec![crate::query::ViewSpec::Files], None);
        assert_eq!(report_work(&index, &tree).walk, 2, "a complete index: the walk alone");

        index.set_initial_freshness(false);
        assert_ne!(index.state().coverage, crate::Coverage::Complete);
        assert!(crate::query::measures_subtrees_view(index.view(), &tree));
        assert_eq!(report_work(&index, &tree).walk, 2 * 2, "the measurement, and the walk");
        // A listing reads no completeness, so a files-only one measures nothing.
        assert!(!crate::query::measures_subtrees_view(index.view(), &flat));
        assert_eq!(report_work(&index, &flat).walk, 2);

        // Two passes, then the root's two children.
        let (refused, visited) = read_report(&index, &tree, 2 * 2 + 2 - 1);
        assert!(
            matches!(refused, ProjectionResult::Limit(QueryLimit { rows_visited: 4, .. })),
            "{refused:?}"
        );
        assert_eq!(visited, 2 * 2);
        let (answer, visited) = read_report(&index, &tree, 2 * 2 + 2);
        assert!(matches!(answer, ProjectionResult::Report(_)), "{answer:?}");
        assert_eq!(visited, 2 * 2 + 2);
    }

    /// Ending a level far below the root takes no stack per level climbed.
    ///
    /// From the deepest directory of a chain, the next directory at that depth is found
    /// only after climbing every level back to the root. That climb used to recurse once
    /// per level; on a thread with a deliberately small stack it overflowed, where a loop
    /// needs none of it.
    #[test]
    fn climbing_out_of_a_deep_chain_needs_no_stack_per_level() {
        const LEVELS: u32 = 1_000;
        let mut index = crate::Index::new_opened_with_scope_types_and_journal_capacity_bytes(
            "/root",
            crate::ScanScope::default(),
            crate::classify::TypeRegistry::compiled_shared(),
            crate::DEFAULT_JOURNAL_CAPACITY_BYTES,
        );
        let mut deepest = PathBuf::new();
        let mut ops = Vec::new();
        for _ in 0..LEVELS {
            deepest.push("d");
            ops.push(crate::Op::Upsert {
                path: deepest.clone(),
                kind: crate::EntryKind::Dir,
                attrs: crate::Attrs::default(),
            });
        }
        index.apply_ok(&crate::Observation::new(ops));

        let next = std::thread::Builder::new()
            .stack_size(64 * 1024)
            .spawn(move || {
                let mut spent = 0;
                directory_at_depth(&index, Path::new(""), LEVELS, Some(&deepest), true, &mut spent)
            })
            .expect("spawn the climbing thread")
            .join()
            .expect("the climb finished within a small stack");
        assert_eq!(next, None, "a chain has no second directory at its deepest level");
    }

    /// A `volumes` view is charged the two passes it makes: one, before capacity is
    /// observed, to find where the root enters each filesystem, and the report's own
    /// (review F2 on #209). Pinned, as the directory charge above is.
    #[test]
    fn a_volumes_report_is_charged_both_of_its_passes() {
        let mut index = crate::Index::new("/root");
        index.apply_ok(&crate::Observation::new(vec![
            crate::Op::Upsert {
                path: "a.bin".into(),
                kind: crate::EntryKind::File,
                attrs: crate::Attrs::default(),
            },
            crate::Op::Upsert {
                path: "b.bin".into(),
                kind: crate::EntryKind::File,
                attrs: crate::Attrs::default(),
            },
        ]));
        let views = |views: Vec<crate::query::ViewSpec>| crate::query::Query {
            views,
            ..crate::query::Query::default()
        };
        assert_eq!(report_work(&index, &views(vec![crate::query::ViewSpec::Volumes])).total(), 4);
        // Under a selection walk: two passes for the walk, then the view's two.
        let mut filtered = views(vec![crate::query::ViewSpec::Volumes]);
        filtered.selection.filter.kinds = vec![crate::EntryKind::File];
        filtered.selection.filter.min_size = Some(1);
        assert!(filtered.needs_selection_walk());
        assert_eq!(report_work(&index, &filtered).total(), 2 + 4);
    }

    /// A one-filesystem walk entered no filesystem but its root's, so a `volumes` view finds
    /// that without a pass before capacity is observed, and is charged the report's alone
    /// (review K4 on #209).
    #[test]
    fn a_one_filesystem_volumes_report_is_charged_its_one_pass() {
        let mut index = crate::Index::new_with_scope(
            "/root",
            crate::ScanScope { one_filesystem: true, ..crate::ScanScope::default() },
        );
        index.apply_ok(&crate::Observation::new(vec![
            crate::Op::Upsert {
                path: "a.bin".into(),
                kind: crate::EntryKind::File,
                attrs: crate::Attrs::default(),
            },
            crate::Op::Upsert {
                path: "b.bin".into(),
                kind: crate::EntryKind::File,
                attrs: crate::Attrs::default(),
            },
        ]));
        let views = |views: Vec<crate::query::ViewSpec>| crate::query::Query {
            views,
            ..crate::query::Query::default()
        };
        assert_eq!(report_work(&index, &views(vec![crate::query::ViewSpec::Volumes])).total(), 2);
        let mut filtered = views(vec![crate::query::ViewSpec::Volumes]);
        filtered.selection.filter.kinds = vec![crate::EntryKind::File];
        filtered.selection.filter.min_size = Some(1);
        assert!(filtered.needs_selection_walk());
        assert_eq!(report_work(&index, &filtered).total(), 2 + 2);
    }
}
