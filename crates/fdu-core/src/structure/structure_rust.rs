//! Rust code-structure extractor (`syn`).

use std::sync::mpsc;

use proc_macro2::Span;
use syn::spanned::Spanned as _;
use syn::visit::{self, Visit};

use super::{
    ByteSpan, EntityKind, ExtractionLimits, FileOutcome, FileStructure, LineIndex,
    MAX_FILE_RELATION_TARGET_BYTES, RelationKind, StructureEntity, StructureExtractor,
    StructureLanguage, StructureRelation, check_recursion_preflight, decode_utf8,
    enforce_per_file_limits,
};

struct RustParseJob {
    language: StructureLanguage,
    source: Vec<u8>,
    limits: ExtractionLimits,
}

/// Per-worker 8 MiB Rust parser thread used by batch graph export.
///
/// Always executes `syn::parse_file` on a helper thread it owns (never on the caller thread),
/// so the caller's own `proc-macro2` spans are never touched, and a parser panic becomes the
/// file's [`FileOutcome::ParseError`]. The helper clears its thread-local span table after
/// every file (see [`parse_job`]), so it lives as long as the worker that owns it.
#[derive(Default)]
pub(crate) struct RustParserWorker {
    tx: Option<mpsc::SyncSender<RustParseJob>>,
    rx: Option<mpsc::Receiver<(FileOutcome, Vec<u8>)>>,
    handle: Option<std::thread::JoinHandle<()>>,
}

/// Extract one job on the helper thread, then clear the thread's `proc-macro2` span table.
///
/// With `span-locations`, `proc-macro2` keeps a copy of every source it tokenizes, with its
/// line table, in a thread-local map until the thread exits or the map is invalidated. Kept,
/// it grows by the size of every file the helper parses, and each copy sits among the parse
/// allocations of later files, so the parser's heap cannot shrink after a large file either.
/// No span outlives the job: the outcome holds only byte offsets and owned strings.
fn parse_job(job: &RustParseJob) -> FileOutcome {
    let outcome = match std::str::from_utf8(&job.source) {
        Ok(text) => extract_rust_on_isolated_thread(job.language, &job.source, text, &job.limits),
        Err(err) => {
            FileOutcome::Unsupported(format!("non-UTF-8 source at byte {}", err.valid_up_to()))
        }
    };
    proc_macro2::extra::invalidate_current_thread_spans();
    outcome
}

impl RustParserWorker {
    fn teardown(&mut self) {
        drop(self.tx.take());
        drop(self.rx.take());
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }

    fn ensure_thread(&mut self) -> Result<(), FileOutcome> {
        if self.tx.is_some() {
            return Ok(());
        }
        let (job_tx, job_rx) = mpsc::sync_channel::<RustParseJob>(1);
        let (res_tx, res_rx) = mpsc::sync_channel::<(FileOutcome, Vec<u8>)>(1);
        let handle = std::thread::Builder::new()
            .name("fdu-rust-parse-worker".to_owned())
            .stack_size(8 * 1024 * 1024)
            .spawn(move || {
                while let Ok(job) = job_rx.recv() {
                    let outcome = parse_job(&job);
                    if res_tx.send((outcome, job.source)).is_err() {
                        break;
                    }
                }
            })
            .map_err(|err| {
                FileOutcome::IoError(format!("failed to spawn rust parser thread: {err}"))
            })?;
        self.tx = Some(job_tx);
        self.rx = Some(res_rx);
        self.handle = Some(handle);
        Ok(())
    }

    pub(crate) fn extract_owned(
        &mut self,
        language: StructureLanguage,
        source_buf: &mut Vec<u8>,
        limits: &ExtractionLimits,
    ) -> FileOutcome {
        if language != StructureLanguage::Rust {
            return FileOutcome::Inapplicable;
        }
        if source_buf.len() > limits.max_file_bytes {
            return FileOutcome::Capped(format!(
                "file has {} bytes, exceeding max_file_bytes ({})",
                source_buf.len(),
                limits.max_file_bytes
            ));
        }
        if u32::try_from(source_buf.len()).is_err() {
            return FileOutcome::Capped("source exceeds 4 GiB parser byte-offset limit".to_owned());
        }
        if let Err(outcome) = decode_utf8(source_buf) {
            return outcome;
        }
        if let Err(capped) = check_recursion_preflight(source_buf, language) {
            return capped;
        }
        if let Err(outcome) = self.ensure_thread() {
            return outcome;
        }
        let owned = std::mem::take(source_buf);
        let Some(tx) = self.tx.as_ref() else {
            *source_buf = owned;
            return FileOutcome::IoError("rust parser worker channel missing".to_owned());
        };
        if tx.send(RustParseJob { language, source: owned, limits: *limits }).is_err() {
            self.teardown();
            return FileOutcome::ParseError("rust parser thread panicked".to_owned());
        }
        if let Some(Ok((outcome, returned))) = self.rx.as_ref().map(mpsc::Receiver::recv) {
            *source_buf = returned;
            outcome
        } else {
            self.teardown();
            FileOutcome::ParseError("rust parser thread panicked".to_owned())
        }
    }
}

impl Drop for RustParserWorker {
    fn drop(&mut self) {
        self.teardown();
    }
}

/// Pure-Rust declaration and import extractor for Rust backed by `syn`.
pub(super) struct RustExtractor;

impl StructureExtractor for RustExtractor {
    fn id(&self) -> &'static str {
        "syn-rust"
    }

    fn version(&self) -> u16 {
        1
    }

    fn languages(&self) -> &'static [StructureLanguage] {
        &[StructureLanguage::Rust]
    }

    fn is_cacheable(&self) -> bool {
        true
    }

    fn extract(
        &self,
        language: StructureLanguage,
        source: &[u8],
        limits: &ExtractionLimits,
    ) -> FileOutcome {
        if language != StructureLanguage::Rust {
            return FileOutcome::Inapplicable;
        }
        if source.len() > limits.max_file_bytes {
            return FileOutcome::Capped(format!(
                "file has {} bytes, exceeding max_file_bytes ({})",
                source.len(),
                limits.max_file_bytes
            ));
        }
        if u32::try_from(source.len()).is_err() {
            return FileOutcome::Capped("source exceeds 4 GiB parser byte-offset limit".to_owned());
        }
        let text = match decode_utf8(source) {
            Ok(text) => text,
            Err(outcome) => return outcome,
        };
        if let Err(capped) = check_recursion_preflight(source, language) {
            return capped;
        }

        // Run `syn::parse_file` + AST traversal on an isolated scoped thread so
        // `proc-macro2`'s thread-local `SOURCE_MAP` (populated when `span-locations` is
        // enabled) is torn down when the thread exits: zero retained source leak, zero
        // 4 GiB cumulative `u32` span wraparound, and zero interference with any caller
        // thread spans or proc-macro contexts.
        std::thread::scope(|scope| {
            let spawned = std::thread::Builder::new()
                .name("fdu-rust-parse".to_owned())
                .stack_size(8 * 1024 * 1024)
                .spawn_scoped(scope, || {
                    extract_rust_on_isolated_thread(language, source, text, limits)
                });
            match spawned {
                Ok(handle) => match handle.join() {
                    Ok(outcome) => outcome,
                    Err(_) => FileOutcome::ParseError("rust parser thread panicked".to_owned()),
                },
                Err(err) => {
                    FileOutcome::IoError(format!("failed to spawn rust parser thread: {err}"))
                }
            }
        })
    }
}

fn extract_rust_on_isolated_thread(
    language: StructureLanguage,
    source: &[u8],
    text: &str,
    limits: &ExtractionLimits,
) -> FileOutcome {
    let file = match syn::parse_file(text) {
        Ok(file) => file,
        Err(err) => return FileOutcome::ParseError(err.to_string()),
    };

    // `syn::parse_file` strips a leading UTF-8 BOM and optional `#!...` shebang line
    // before constructing `proc_macro2` spans; translate spans back into original bytes.
    let bom_len = if text.starts_with('\u{feff}') { 3 } else { 0 };
    let prefix = bom_len + file.shebang.as_ref().map_or(0, String::len);

    let mut visitor = RustVisitor {
        source: text,
        prefix,
        line_index: LineIndex::new(source),
        limits: *limits,
        parent_stack: Vec::new(),
        entities: Vec::new(),
        relations: Vec::new(),
        relation_target_bytes: 0,
        capped: None,
    };
    visitor.visit_file(&file);

    if let Some(reason) = visitor.capped {
        return FileOutcome::Capped(reason);
    }
    if let Err(capped) = enforce_per_file_limits(&visitor.entities, &visitor.relations, limits) {
        return capped;
    }

    FileOutcome::Admitted(FileStructure::new(language, visitor.entities, visitor.relations))
}

struct RustVisitor<'a> {
    source: &'a str,
    prefix: usize,
    line_index: LineIndex,
    limits: ExtractionLimits,
    parent_stack: Vec<usize>,
    entities: Vec<StructureEntity>,
    relations: Vec<StructureRelation>,
    relation_target_bytes: usize,
    capped: Option<String>,
}

impl RustVisitor<'_> {
    fn byte_span(&self, span: Span) -> ByteSpan {
        let range = span.byte_range();
        let start = self.prefix.saturating_add(range.start).min(self.source.len());
        let end = self.prefix.saturating_add(range.end).min(self.source.len());
        ByteSpan::new(start, end)
    }

    fn compact_span_text(&self, span: Span) -> String {
        let byte_span = self.byte_span(span);
        self.source
            .get(byte_span.start..byte_span.end)
            .map_or_else(String::new, collapse_whitespace)
    }

    fn path_text(&self, path: &syn::Path) -> String {
        let text = self.compact_span_text(path.span());
        if !text.is_empty() {
            return text;
        }
        let mut out = String::new();
        if path.leading_colon.is_some() {
            out.push_str("::");
        }
        for (i, seg) in path.segments.iter().enumerate() {
            if i > 0 {
                out.push_str("::");
            }
            out.push_str(&seg.ident.to_string());
        }
        out
    }

    fn push_visibility(&self, vis: &syn::Visibility, modifiers: &mut Vec<String>) {
        match vis {
            syn::Visibility::Public(_) => modifiers.push("pub".to_owned()),
            syn::Visibility::Restricted(_) => {
                let text = self.compact_span_text(vis.span());
                if text.is_empty() {
                    modifiers.push("pub".to_owned());
                } else {
                    modifiers.push(text);
                }
            }
            syn::Visibility::Inherited => {}
        }
    }

    fn push_entity(
        &mut self,
        kind: EntityKind,
        name: String,
        byte_span: ByteSpan,
        name_span: ByteSpan,
        modifiers: Vec<String>,
    ) -> Option<usize> {
        if self.capped.is_some() {
            return None;
        }
        if self.entities.len() >= self.limits.max_entities_per_file {
            self.capped = Some(format!(
                "file exceeded max_entities_per_file ({})",
                self.limits.max_entities_per_file
            ));
            return None;
        }
        let idx = self.entities.len();
        let parent = self.parent_stack.last().copied();
        let line_span = self.line_index.line_span(byte_span);
        self.entities.push(StructureEntity::new(
            kind, name, parent, byte_span, name_span, line_span, modifiers,
        ));
        Some(idx)
    }

    fn reserve_relation(&mut self, target_len: usize) -> bool {
        if self.capped.is_some() {
            return false;
        }
        if self.relations.len() >= self.limits.max_relations_per_file {
            self.capped = Some(format!(
                "file exceeded max_relations_per_file ({})",
                self.limits.max_relations_per_file
            ));
            return false;
        }
        let next_bytes = self.relation_target_bytes.saturating_add(target_len);
        if next_bytes > MAX_FILE_RELATION_TARGET_BYTES {
            self.capped = Some(format!(
                "file relation targets exceeded per-file byte limit ({MAX_FILE_RELATION_TARGET_BYTES})"
            ));
            return false;
        }
        self.relation_target_bytes = next_bytes;
        true
    }

    fn push_relation(
        &mut self,
        kind: RelationKind,
        source: Option<usize>,
        target: String,
        byte_span: ByteSpan,
    ) {
        if !self.reserve_relation(target.len()) {
            return;
        }
        self.relations.push(StructureRelation::new(kind, source, target, byte_span));
    }

    fn push_named_fields(&mut self, fields: &syn::FieldsNamed) {
        for field in &fields.named {
            if self.capped.is_some() {
                return;
            }
            if let Some(ident) = &field.ident {
                let mut modifiers = Vec::new();
                self.push_visibility(&field.vis, &mut modifiers);
                let _ = self.push_entity(
                    EntityKind::Field,
                    ident.to_string(),
                    self.byte_span(field.span()),
                    self.byte_span(ident.span()),
                    modifiers,
                );
            }
        }
    }

    fn push_supertrait_bounds<'a>(
        &mut self,
        trait_idx: usize,
        bounds: impl IntoIterator<Item = &'a syn::TypeParamBound>,
    ) {
        for bound in bounds {
            if self.capped.is_some() {
                return;
            }
            if let syn::TypeParamBound::Trait(trait_bound) = bound
                && matches!(trait_bound.modifier, syn::TraitBoundModifier::None)
            {
                let target = self.path_text(&trait_bound.path);
                let byte_span = self.byte_span(trait_bound.path.span());
                self.push_relation(RelationKind::Inherits, Some(trait_idx), target, byte_span);
            }
        }
    }

    fn collect_use_tree(
        &mut self,
        tree: &syn::UseTree,
        branch_start: usize,
        leading_colon: bool,
        segments: &mut Vec<String>,
    ) {
        if self.capped.is_some() {
            return;
        }
        match tree {
            syn::UseTree::Path(node) => {
                segments.push(node.ident.to_string());
                self.collect_use_tree(&node.tree, branch_start, leading_colon, segments);
                segments.pop();
            }
            syn::UseTree::Group(node) => {
                for child in &node.items {
                    if self.capped.is_some() {
                        return;
                    }
                    let child_start = self.byte_span(child.span()).start;
                    self.collect_use_tree(child, child_start, leading_colon, segments);
                }
            }
            syn::UseTree::Name(node) => {
                self.push_use_ident_leaf(
                    &node.ident,
                    branch_start,
                    self.byte_span(node.span()).end,
                    leading_colon,
                    segments,
                );
            }
            syn::UseTree::Rename(node) => {
                self.push_use_ident_leaf(
                    &node.ident,
                    branch_start,
                    self.byte_span(node.span()).end,
                    leading_colon,
                    segments,
                );
            }
            syn::UseTree::Glob(node) => {
                let target_len = use_target_len(leading_colon, segments, Some("*"));
                if !self.reserve_relation(target_len) {
                    return;
                }
                let target = format_use_target(leading_colon, segments, Some("*"));
                let end = self.byte_span(node.span()).end;
                self.relations.push(StructureRelation::new(
                    RelationKind::Imports,
                    self.parent_stack.last().copied(),
                    target,
                    ByteSpan::new(branch_start, end),
                ));
            }
        }
    }

    fn push_use_ident_leaf(
        &mut self,
        ident: &syn::Ident,
        branch_start: usize,
        end: usize,
        leading_colon: bool,
        segments: &[String],
    ) {
        let name = ident.to_string();
        let leaf = if name == "self" && !segments.is_empty() { None } else { Some(name.as_str()) };
        let target_len = use_target_len(leading_colon, segments, leaf);
        if !self.reserve_relation(target_len) {
            return;
        }
        let target = format_use_target(leading_colon, segments, leaf);
        self.relations.push(StructureRelation::new(
            RelationKind::Imports,
            self.parent_stack.last().copied(),
            target,
            ByteSpan::new(branch_start, end),
        ));
    }
}

impl<'ast> Visit<'ast> for RustVisitor<'_> {
    fn visit_item_mod(&mut self, node: &'ast syn::ItemMod) {
        if self.capped.is_some() {
            return;
        }
        let mut modifiers = Vec::new();
        self.push_visibility(&node.vis, &mut modifiers);
        if node.unsafety.is_some() {
            modifiers.push("unsafe".to_owned());
        }
        let Some(idx) = self.push_entity(
            EntityKind::Namespace,
            node.ident.to_string(),
            self.byte_span(node.span()),
            self.byte_span(node.ident.span()),
            modifiers,
        ) else {
            return;
        };
        if node.content.is_some() {
            self.parent_stack.push(idx);
            visit::visit_item_mod(self, node);
            self.parent_stack.pop();
        }
    }

    fn visit_item_struct(&mut self, node: &'ast syn::ItemStruct) {
        if self.capped.is_some() {
            return;
        }
        let mut modifiers = Vec::new();
        self.push_visibility(&node.vis, &mut modifiers);
        let Some(idx) = self.push_entity(
            EntityKind::Struct,
            node.ident.to_string(),
            self.byte_span(node.span()),
            self.byte_span(node.ident.span()),
            modifiers,
        ) else {
            return;
        };
        self.parent_stack.push(idx);
        if let syn::Fields::Named(fields) = &node.fields {
            self.push_named_fields(fields);
        }
        if self.capped.is_none() {
            visit::visit_item_struct(self, node);
        }
        self.parent_stack.pop();
    }

    fn visit_item_enum(&mut self, node: &'ast syn::ItemEnum) {
        if self.capped.is_some() {
            return;
        }
        let mut modifiers = Vec::new();
        self.push_visibility(&node.vis, &mut modifiers);
        let Some(idx) = self.push_entity(
            EntityKind::Enum,
            node.ident.to_string(),
            self.byte_span(node.span()),
            self.byte_span(node.ident.span()),
            modifiers,
        ) else {
            return;
        };
        self.parent_stack.push(idx);
        for variant in &node.variants {
            if self.capped.is_some() {
                break;
            }
            let _ = self.push_entity(
                EntityKind::Field,
                variant.ident.to_string(),
                self.byte_span(variant.span()),
                self.byte_span(variant.ident.span()),
                Vec::new(),
            );
        }
        if self.capped.is_none() {
            visit::visit_item_enum(self, node);
        }
        self.parent_stack.pop();
    }

    fn visit_item_union(&mut self, node: &'ast syn::ItemUnion) {
        if self.capped.is_some() {
            return;
        }
        let mut modifiers = Vec::new();
        self.push_visibility(&node.vis, &mut modifiers);
        let Some(idx) = self.push_entity(
            EntityKind::Union,
            node.ident.to_string(),
            self.byte_span(node.span()),
            self.byte_span(node.ident.span()),
            modifiers,
        ) else {
            return;
        };
        self.parent_stack.push(idx);
        self.push_named_fields(&node.fields);
        if self.capped.is_none() {
            visit::visit_item_union(self, node);
        }
        self.parent_stack.pop();
    }

    fn visit_item_trait(&mut self, node: &'ast syn::ItemTrait) {
        if self.capped.is_some() {
            return;
        }
        let mut modifiers = Vec::new();
        self.push_visibility(&node.vis, &mut modifiers);
        if node.unsafety.is_some() {
            modifiers.push("unsafe".to_owned());
        }
        if node.auto_token.is_some() {
            modifiers.push("auto".to_owned());
        }
        let Some(idx) = self.push_entity(
            EntityKind::Trait,
            node.ident.to_string(),
            self.byte_span(node.span()),
            self.byte_span(node.ident.span()),
            modifiers,
        ) else {
            return;
        };
        self.push_supertrait_bounds(idx, &node.supertraits);
        if self.capped.is_none() {
            self.parent_stack.push(idx);
            visit::visit_item_trait(self, node);
            self.parent_stack.pop();
        }
    }

    fn visit_item_trait_alias(&mut self, node: &'ast syn::ItemTraitAlias) {
        if self.capped.is_some() {
            return;
        }
        let mut modifiers = Vec::new();
        self.push_visibility(&node.vis, &mut modifiers);
        let Some(idx) = self.push_entity(
            EntityKind::Trait,
            node.ident.to_string(),
            self.byte_span(node.span()),
            self.byte_span(node.ident.span()),
            modifiers,
        ) else {
            return;
        };
        self.push_supertrait_bounds(idx, &node.bounds);
        if self.capped.is_none() {
            visit::visit_item_trait_alias(self, node);
        }
    }

    fn visit_item_type(&mut self, node: &'ast syn::ItemType) {
        if self.capped.is_some() {
            return;
        }
        let mut modifiers = Vec::new();
        self.push_visibility(&node.vis, &mut modifiers);
        if self
            .push_entity(
                EntityKind::TypeAlias,
                node.ident.to_string(),
                self.byte_span(node.span()),
                self.byte_span(node.ident.span()),
                modifiers,
            )
            .is_none()
        {
            return;
        }
        visit::visit_item_type(self, node);
    }

    fn visit_item_impl(&mut self, node: &'ast syn::ItemImpl) {
        if self.capped.is_some() {
            return;
        }
        let mut modifiers = Vec::new();
        if node.defaultness.is_some() {
            modifiers.push("default".to_owned());
        }
        if node.unsafety.is_some() {
            modifiers.push("unsafe".to_owned());
        }
        let self_ty_span = self.byte_span(node.self_ty.span());
        let self_ty_text = self.compact_span_text(node.self_ty.span());

        let (name, name_span, trait_relation) = if let Some((bang, trait_path, _)) = &node.trait_ {
            let trait_text = self.path_text(trait_path);
            let trait_span = self.byte_span(trait_path.span());
            let name = if bang.is_some() {
                format!("!{trait_text} for {self_ty_text}")
            } else {
                format!("{trait_text} for {self_ty_text}")
            };
            let start = bang.as_ref().map_or(trait_span.start, |b| self.byte_span(b.span()).start);
            let name_span = ByteSpan::new(start, self_ty_span.end);
            let rel = bang.is_none().then_some((trait_text, trait_span));
            (name, name_span, rel)
        } else {
            (self_ty_text, self_ty_span, None)
        };

        let Some(idx) = self.push_entity(
            EntityKind::Impl,
            name,
            self.byte_span(node.span()),
            name_span,
            modifiers,
        ) else {
            return;
        };
        if let Some((target, trait_span)) = trait_relation {
            self.push_relation(RelationKind::Implements, Some(idx), target, trait_span);
        }
        if self.capped.is_none() {
            self.parent_stack.push(idx);
            visit::visit_item_impl(self, node);
            self.parent_stack.pop();
        }
    }

    fn visit_item_fn(&mut self, node: &'ast syn::ItemFn) {
        if self.capped.is_some() {
            return;
        }
        let mut modifiers = Vec::new();
        self.push_visibility(&node.vis, &mut modifiers);
        push_signature_modifiers(&node.sig, &mut modifiers);
        let Some(idx) = self.push_entity(
            EntityKind::Function,
            node.sig.ident.to_string(),
            self.byte_span(node.span()),
            self.byte_span(node.sig.ident.span()),
            modifiers,
        ) else {
            return;
        };
        self.parent_stack.push(idx);
        visit::visit_item_fn(self, node);
        self.parent_stack.pop();
    }

    fn visit_item_const(&mut self, node: &'ast syn::ItemConst) {
        if self.capped.is_some() {
            return;
        }
        let mut modifiers = Vec::new();
        self.push_visibility(&node.vis, &mut modifiers);
        modifiers.push("const".to_owned());
        let Some(idx) = self.push_entity(
            EntityKind::Constant,
            node.ident.to_string(),
            self.byte_span(node.span()),
            self.byte_span(node.ident.span()),
            modifiers,
        ) else {
            return;
        };
        self.parent_stack.push(idx);
        visit::visit_item_const(self, node);
        self.parent_stack.pop();
    }

    fn visit_item_static(&mut self, node: &'ast syn::ItemStatic) {
        if self.capped.is_some() {
            return;
        }
        let mut modifiers = Vec::new();
        self.push_visibility(&node.vis, &mut modifiers);
        modifiers.push("static".to_owned());
        if matches!(node.mutability, syn::StaticMutability::Mut(_)) {
            modifiers.push("mut".to_owned());
        }
        let Some(idx) = self.push_entity(
            EntityKind::Constant,
            node.ident.to_string(),
            self.byte_span(node.span()),
            self.byte_span(node.ident.span()),
            modifiers,
        ) else {
            return;
        };
        self.parent_stack.push(idx);
        visit::visit_item_static(self, node);
        self.parent_stack.pop();
    }

    fn visit_item_use(&mut self, node: &'ast syn::ItemUse) {
        if self.capped.is_some() {
            return;
        }
        let leading_colon = node.leading_colon.is_some();
        let start = node.leading_colon.as_ref().map_or_else(
            || self.byte_span(node.tree.span()).start,
            |colon| self.byte_span(colon.span()).start,
        );
        let mut segments = Vec::new();
        self.collect_use_tree(&node.tree, start, leading_colon, &mut segments);
    }

    fn visit_trait_item_fn(&mut self, node: &'ast syn::TraitItemFn) {
        if self.capped.is_some() {
            return;
        }
        let mut modifiers = Vec::new();
        push_signature_modifiers(&node.sig, &mut modifiers);
        let Some(idx) = self.push_entity(
            EntityKind::Method,
            node.sig.ident.to_string(),
            self.byte_span(node.span()),
            self.byte_span(node.sig.ident.span()),
            modifiers,
        ) else {
            return;
        };
        self.parent_stack.push(idx);
        visit::visit_trait_item_fn(self, node);
        self.parent_stack.pop();
    }

    fn visit_trait_item_type(&mut self, node: &'ast syn::TraitItemType) {
        if self.capped.is_some() {
            return;
        }
        if self
            .push_entity(
                EntityKind::TypeAlias,
                node.ident.to_string(),
                self.byte_span(node.span()),
                self.byte_span(node.ident.span()),
                Vec::new(),
            )
            .is_none()
        {
            return;
        }
        visit::visit_trait_item_type(self, node);
    }

    fn visit_trait_item_const(&mut self, node: &'ast syn::TraitItemConst) {
        if self.capped.is_some() {
            return;
        }
        let Some(idx) = self.push_entity(
            EntityKind::Constant,
            node.ident.to_string(),
            self.byte_span(node.span()),
            self.byte_span(node.ident.span()),
            vec!["const".to_owned()],
        ) else {
            return;
        };
        self.parent_stack.push(idx);
        visit::visit_trait_item_const(self, node);
        self.parent_stack.pop();
    }

    fn visit_impl_item_fn(&mut self, node: &'ast syn::ImplItemFn) {
        if self.capped.is_some() {
            return;
        }
        let mut modifiers = Vec::new();
        self.push_visibility(&node.vis, &mut modifiers);
        if node.defaultness.is_some() {
            modifiers.push("default".to_owned());
        }
        push_signature_modifiers(&node.sig, &mut modifiers);
        let Some(idx) = self.push_entity(
            EntityKind::Method,
            node.sig.ident.to_string(),
            self.byte_span(node.span()),
            self.byte_span(node.sig.ident.span()),
            modifiers,
        ) else {
            return;
        };
        self.parent_stack.push(idx);
        visit::visit_impl_item_fn(self, node);
        self.parent_stack.pop();
    }

    fn visit_impl_item_type(&mut self, node: &'ast syn::ImplItemType) {
        if self.capped.is_some() {
            return;
        }
        let mut modifiers = Vec::new();
        self.push_visibility(&node.vis, &mut modifiers);
        if node.defaultness.is_some() {
            modifiers.push("default".to_owned());
        }
        if self
            .push_entity(
                EntityKind::TypeAlias,
                node.ident.to_string(),
                self.byte_span(node.span()),
                self.byte_span(node.ident.span()),
                modifiers,
            )
            .is_none()
        {
            return;
        }
        visit::visit_impl_item_type(self, node);
    }

    fn visit_impl_item_const(&mut self, node: &'ast syn::ImplItemConst) {
        if self.capped.is_some() {
            return;
        }
        let mut modifiers = Vec::new();
        self.push_visibility(&node.vis, &mut modifiers);
        if node.defaultness.is_some() {
            modifiers.push("default".to_owned());
        }
        modifiers.push("const".to_owned());
        let Some(idx) = self.push_entity(
            EntityKind::Constant,
            node.ident.to_string(),
            self.byte_span(node.span()),
            self.byte_span(node.ident.span()),
            modifiers,
        ) else {
            return;
        };
        self.parent_stack.push(idx);
        visit::visit_impl_item_const(self, node);
        self.parent_stack.pop();
    }

    fn visit_foreign_item_fn(&mut self, node: &'ast syn::ForeignItemFn) {
        if self.capped.is_some() {
            return;
        }
        let mut modifiers = Vec::new();
        self.push_visibility(&node.vis, &mut modifiers);
        push_signature_modifiers(&node.sig, &mut modifiers);
        if !modifiers.iter().any(|m| m == "extern") {
            modifiers.push("extern".to_owned());
        }
        if self
            .push_entity(
                EntityKind::Function,
                node.sig.ident.to_string(),
                self.byte_span(node.span()),
                self.byte_span(node.sig.ident.span()),
                modifiers,
            )
            .is_none()
        {
            return;
        }
        visit::visit_foreign_item_fn(self, node);
    }

    fn visit_foreign_item_static(&mut self, node: &'ast syn::ForeignItemStatic) {
        if self.capped.is_some() {
            return;
        }
        let mut modifiers = Vec::new();
        self.push_visibility(&node.vis, &mut modifiers);
        modifiers.push("extern".to_owned());
        modifiers.push("static".to_owned());
        if matches!(node.mutability, syn::StaticMutability::Mut(_)) {
            modifiers.push("mut".to_owned());
        }
        if self
            .push_entity(
                EntityKind::Constant,
                node.ident.to_string(),
                self.byte_span(node.span()),
                self.byte_span(node.ident.span()),
                modifiers,
            )
            .is_none()
        {
            return;
        }
        visit::visit_foreign_item_static(self, node);
    }

    fn visit_foreign_item_type(&mut self, node: &'ast syn::ForeignItemType) {
        if self.capped.is_some() {
            return;
        }
        let mut modifiers = Vec::new();
        self.push_visibility(&node.vis, &mut modifiers);
        modifiers.push("extern".to_owned());
        if self
            .push_entity(
                EntityKind::TypeAlias,
                node.ident.to_string(),
                self.byte_span(node.span()),
                self.byte_span(node.ident.span()),
                modifiers,
            )
            .is_none()
        {
            return;
        }
        visit::visit_foreign_item_type(self, node);
    }
}

fn push_signature_modifiers(sig: &syn::Signature, modifiers: &mut Vec<String>) {
    if sig.constness.is_some() {
        modifiers.push("const".to_owned());
    }
    if sig.asyncness.is_some() {
        modifiers.push("async".to_owned());
    }
    if sig.unsafety.is_some() {
        modifiers.push("unsafe".to_owned());
    }
    if sig.abi.is_some() {
        modifiers.push("extern".to_owned());
    }
}

fn collapse_whitespace(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for word in text.split_whitespace() {
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(word);
    }
    out
}

fn use_target_len(leading_colon: bool, segments: &[String], leaf: Option<&str>) -> usize {
    let mut len: usize = if leading_colon { 2 } else { 0 };
    let mut first = true;
    for seg in segments {
        if !first {
            len = len.saturating_add(2);
        }
        len = len.saturating_add(seg.len());
        first = false;
    }
    if let Some(leaf) = leaf {
        if !first {
            len = len.saturating_add(2);
        }
        len = len.saturating_add(leaf.len());
    }
    len
}

fn format_use_target(leading_colon: bool, segments: &[String], leaf: Option<&str>) -> String {
    let mut out = String::with_capacity(use_target_len(leading_colon, segments, leaf));
    if leading_colon {
        out.push_str("::");
    }
    let mut first = true;
    for seg in segments {
        if !first {
            out.push_str("::");
        }
        out.push_str(seg);
        first = false;
    }
    if let Some(leaf) = leaf {
        if !first {
            out.push_str("::");
        }
        out.push_str(leaf);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::RustExtractor;
    use crate::structure::{
        EntityKind, ExtractionLimits, FileOutcome, FileStructure, LineSpan, RelationKind,
        StructureEntity, StructureExtractor, StructureLanguage,
    };

    fn extract_ok(source: &str) -> FileStructure {
        let outcome = RustExtractor.extract(
            StructureLanguage::Rust,
            source.as_bytes(),
            &ExtractionLimits::default(),
        );
        let FileOutcome::Admitted(file) = outcome else {
            panic!("expected Admitted, got {outcome:?}");
        };
        file
    }

    fn find_entity<'a>(
        file: &'a FileStructure,
        kind: EntityKind,
        name: &str,
    ) -> (usize, &'a StructureEntity) {
        let Some(found) =
            file.entities.iter().enumerate().find(|(_, e)| e.kind == kind && e.name == name)
        else {
            panic!("missing entity ({kind}, {name:?}) in {:?}", file.entities);
        };
        found
    }

    #[test]
    fn extracts_modules_external_and_inline() {
        let src = "\
pub mod external;

mod inline_mod {
    pub fn helper() {}
    use std::path::Path;
}
";
        let file = extract_ok(src);
        assert_eq!(file.language, StructureLanguage::Rust);

        let (_, ext) = find_entity(&file, EntityKind::Namespace, "external");
        assert_eq!(ext.parent, None);
        assert_eq!(ext.modifiers, vec!["pub"]);
        assert_eq!(&src[ext.name_span.start..ext.name_span.end], "external");
        assert_eq!(ext.line_span, LineSpan::new(1, 1));

        let (inline_idx, inline_mod) = find_entity(&file, EntityKind::Namespace, "inline_mod");
        assert_eq!(inline_mod.parent, None);
        assert_eq!(inline_mod.modifiers, Vec::<String>::new());
        assert_eq!(inline_mod.line_span, LineSpan::new(3, 6));

        let (_, helper) = find_entity(&file, EntityKind::Function, "helper");
        assert_eq!(helper.parent, Some(inline_idx));
        assert_eq!(helper.modifiers, vec!["pub"]);

        assert_eq!(file.relations.len(), 1);
        assert_eq!(file.relations[0].kind, RelationKind::Imports);
        assert_eq!(file.relations[0].source, Some(inline_idx));
        assert_eq!(file.relations[0].target, "std::path::Path");
    }

    #[test]
    fn extracts_struct_enum_and_union_with_members() {
        let src = "\
pub struct Point {
    pub x: f64,
    y: f64,
}

struct TupleWrapper(i32);

pub enum Color {
    Red,
    Rgb(u8, u8, u8),
    Named { label: String },
}

pub union RawValue {
    pub as_int: i64,
    as_float: f64,
}
";
        let file = extract_ok(src);

        let (point_idx, point) = find_entity(&file, EntityKind::Struct, "Point");
        assert_eq!(point.modifiers, vec!["pub"]);
        assert_eq!(point.line_span, LineSpan::new(1, 4));
        let (_, x_field) = find_entity(&file, EntityKind::Field, "x");
        assert_eq!(x_field.parent, Some(point_idx));
        assert_eq!(x_field.modifiers, vec!["pub"]);
        assert_eq!(&src[x_field.name_span.start..x_field.name_span.end], "x");
        let (_, y_field) = find_entity(&file, EntityKind::Field, "y");
        assert_eq!(y_field.parent, Some(point_idx));
        assert_eq!(y_field.modifiers, Vec::<String>::new());

        let (tuple_idx, _) = find_entity(&file, EntityKind::Struct, "TupleWrapper");
        assert!(!file.entities.iter().any(|e| e.parent == Some(tuple_idx)));

        let (color_idx, color) = find_entity(&file, EntityKind::Enum, "Color");
        assert_eq!(color.modifiers, vec!["pub"]);
        for variant_name in ["Red", "Rgb", "Named"] {
            let (_, v) = find_entity(&file, EntityKind::Field, variant_name);
            assert_eq!(v.parent, Some(color_idx));
            assert_eq!(&src[v.name_span.start..v.name_span.end], variant_name);
        }

        let (union_idx, raw_union) = find_entity(&file, EntityKind::Union, "RawValue");
        assert_eq!(raw_union.modifiers, vec!["pub"]);
        let (_, as_int) = find_entity(&file, EntityKind::Field, "as_int");
        assert_eq!(as_int.parent, Some(union_idx));
        assert_eq!(as_int.modifiers, vec!["pub"]);
        let (_, as_float) = find_entity(&file, EntityKind::Field, "as_float");
        assert_eq!(as_float.parent, Some(union_idx));
    }

    #[test]
    fn extracts_trait_supertraits_and_items() {
        let src = "\
pub unsafe trait Service: Clone + std::fmt::Debug + 'static {
    type Output;
    const VERSION: u32 = 1;
    async fn handle(&self) -> Self::Output;
}
";
        let file = extract_ok(src);

        let (trait_idx, service) = find_entity(&file, EntityKind::Trait, "Service");
        assert_eq!(service.modifiers, vec!["pub", "unsafe"]);

        let (_, assoc_type) = find_entity(&file, EntityKind::TypeAlias, "Output");
        assert_eq!(assoc_type.parent, Some(trait_idx));

        let (_, assoc_const) = find_entity(&file, EntityKind::Constant, "VERSION");
        assert_eq!(assoc_const.parent, Some(trait_idx));
        assert_eq!(assoc_const.modifiers, vec!["const"]);

        let (_, method) = find_entity(&file, EntityKind::Method, "handle");
        assert_eq!(method.parent, Some(trait_idx));
        assert_eq!(method.modifiers, vec!["async"]);

        let inherits: Vec<&str> = file
            .relations
            .iter()
            .filter(|r| r.kind == RelationKind::Inherits && r.source == Some(trait_idx))
            .map(|r| r.target.as_str())
            .collect();
        assert_eq!(inherits, vec!["Clone", "std::fmt::Debug"]);
    }

    #[test]
    fn extracts_type_alias_and_impl_blocks() {
        let src = "\
pub type Alias = Vec<u8>;

struct Widget;

impl Widget {
    pub const KIND: &'static str = \"widget\";
    pub fn new() -> Self {
        Self
    }
}

impl std::fmt::Display for Widget {
    type Dummy = ();
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, \"widget\")
    }
}
";
        let file = extract_ok(src);

        let (_, alias) = find_entity(&file, EntityKind::TypeAlias, "Alias");
        assert_eq!(alias.modifiers, vec!["pub"]);

        let (inherent_idx, inherent) = find_entity(&file, EntityKind::Impl, "Widget");
        assert_eq!(&src[inherent.name_span.start..inherent.name_span.end], "Widget");
        let (_, kind_const) = find_entity(&file, EntityKind::Constant, "KIND");
        assert_eq!(kind_const.parent, Some(inherent_idx));
        assert_eq!(kind_const.modifiers, vec!["pub", "const"]);
        let (_, new_method) = find_entity(&file, EntityKind::Method, "new");
        assert_eq!(new_method.parent, Some(inherent_idx));
        assert_eq!(new_method.modifiers, vec!["pub"]);

        let (trait_impl_idx, trait_impl) =
            find_entity(&file, EntityKind::Impl, "std::fmt::Display for Widget");
        assert_eq!(
            &src[trait_impl.name_span.start..trait_impl.name_span.end],
            "std::fmt::Display for Widget"
        );
        let (_, dummy_type) = find_entity(&file, EntityKind::TypeAlias, "Dummy");
        assert_eq!(dummy_type.parent, Some(trait_impl_idx));
        let (_, fmt_method) = find_entity(&file, EntityKind::Method, "fmt");
        assert_eq!(fmt_method.parent, Some(trait_impl_idx));

        let implements: Vec<_> =
            file.relations.iter().filter(|r| r.kind == RelationKind::Implements).collect();
        assert_eq!(implements.len(), 1);
        assert_eq!(implements[0].source, Some(trait_impl_idx));
        assert_eq!(implements[0].target, "std::fmt::Display");
        assert_eq!(
            &src[implements[0].byte_span.start..implements[0].byte_span.end],
            "std::fmt::Display"
        );
    }

    #[test]
    fn extracts_functions_modifiers_nesting_and_constants() {
        let src = "\
pub const MAX: usize = 10;
pub static mut COUNTER: usize = 0;

pub async unsafe extern \"C\" fn outer() {
    fn inner() {}
    const LOCAL: u8 = 1;
    inner();
}
";
        let file = extract_ok(src);

        let (_, max_const) = find_entity(&file, EntityKind::Constant, "MAX");
        assert_eq!(max_const.modifiers, vec!["pub", "const"]);

        let (_, counter) = find_entity(&file, EntityKind::Constant, "COUNTER");
        assert_eq!(counter.modifiers, vec!["pub", "static", "mut"]);

        let (outer_idx, outer) = find_entity(&file, EntityKind::Function, "outer");
        assert_eq!(outer.parent, None);
        assert_eq!(outer.modifiers, vec!["pub", "async", "unsafe", "extern"]);

        let (_, inner) = find_entity(&file, EntityKind::Function, "inner");
        assert_eq!(inner.parent, Some(outer_idx));

        let (_, local_const) = find_entity(&file, EntityKind::Constant, "LOCAL");
        assert_eq!(local_const.parent, Some(outer_idx));
    }

    #[test]
    fn flattens_nested_use_trees() {
        let src = "\
use std::io::{self, Read, Write as W};
use crate::foo::*;
use a::{b::{self as b_mod, c}, d::e};
use ::core::mem::size_of;
";
        let file = extract_ok(src);
        let targets: Vec<&str> = file
            .relations
            .iter()
            .filter(|r| r.kind == RelationKind::Imports)
            .map(|r| r.target.as_str())
            .collect();
        assert_eq!(
            targets,
            vec![
                "std::io",
                "std::io::Read",
                "std::io::Write",
                "crate::foo::*",
                "a::b",
                "a::b::c",
                "a::d::e",
                "::core::mem::size_of",
            ]
        );
        assert!(file.relations.iter().all(|r| r.source.is_none()));
        assert_eq!(
            &src[file.relations[3].byte_span.start..file.relations[3].byte_span.end],
            "crate::foo::*"
        );
    }

    #[test]
    fn preserves_bom_shebang_and_unicode_spans() {
        let src = "\u{feff}#!/usr/bin/env rust-script\r\nfn café() {}\r\n";
        let file = extract_ok(src);
        let (_, func) = find_entity(&file, EntityKind::Function, "café");
        assert_eq!(&src[func.name_span.start..func.name_span.end], "café");
        assert_eq!(&src[func.byte_span.start..func.byte_span.end], "fn café() {}");
        assert_eq!(func.line_span, LineSpan::new(2, 2));
    }

    #[test]
    fn rejects_non_utf8_syntax_errors_and_limits() {
        let invalid_utf8 = b"fn bad() { \xff }";
        let outcome = RustExtractor.extract(
            StructureLanguage::Rust,
            invalid_utf8,
            &ExtractionLimits::default(),
        );
        assert!(matches!(outcome, FileOutcome::Unsupported(_)));

        let syntax_err = b"fn broken( {";
        let outcome = RustExtractor.extract(
            StructureLanguage::Rust,
            syntax_err,
            &ExtractionLimits::default(),
        );
        assert!(matches!(outcome, FileOutcome::ParseError(_)));

        let entity_capped = RustExtractor.extract(
            StructureLanguage::Rust,
            b"fn a() {}\nfn b() {}\n",
            &ExtractionLimits::default().with_per_file_limits(1, 100),
        );
        assert!(matches!(entity_capped, FileOutcome::Capped(_)));

        let relation_capped = RustExtractor.extract(
            StructureLanguage::Rust,
            b"use a::{B, C};\n",
            &ExtractionLimits::default().with_per_file_limits(100, 1),
        );
        assert!(matches!(relation_capped, FileOutcome::Capped(_)));

        let bytes_capped = RustExtractor.extract(
            StructureLanguage::Rust,
            b"fn a() {}",
            &ExtractionLimits::default().with_max_file_bytes(4),
        );
        assert!(matches!(bytes_capped, FileOutcome::Capped(_)));

        let wrong_lang = RustExtractor.extract(
            StructureLanguage::Python,
            b"fn a() {}",
            &ExtractionLimits::default(),
        );
        assert_eq!(wrong_lang, FileOutcome::Inapplicable);
    }

    #[test]
    fn isolates_proc_macro2_spans_across_repeated_parses() {
        // Hold a caller-thread span across multiple extractions to confirm the
        // extractor neither leaks into nor invalidates caller-thread `SOURCE_MAP`.
        let caller_file = syn::parse_file("fn caller_owned() {}").expect("parse caller file");
        let caller_span = syn::spanned::Spanned::span(&caller_file.items[0]);
        let before = caller_span.byte_range();

        for i in 0..32 {
            let src = format!("pub fn item_{i}() {{}}\n");
            let file = extract_ok(&src);
            assert_eq!(file.entities.len(), 1);
            let e = &file.entities[0];
            assert_eq!(&src[e.name_span.start..e.name_span.end], format!("item_{i}"));
        }

        assert_eq!(caller_span.byte_range(), before);
    }

    #[test]
    fn short_circuits_multiplicative_use_tree_expansion() {
        // Long shared prefix × many leaves would exceed MAX_FILE_RELATION_TARGET_BYTES
        // if expanded before checking limits.
        let mut src = String::from("use ");
        for _ in 0..400 {
            src.push_str("aaaaaaaaaa::");
        }
        src.push('{');
        for i in 0..1200 {
            if i > 0 {
                src.push_str(", ");
            }
            src.push('x');
        }
        src.push_str("};\n");
        let outcome = RustExtractor.extract(
            StructureLanguage::Rust,
            src.as_bytes(),
            &ExtractionLimits::default(),
        );
        assert!(matches!(outcome, FileOutcome::Capped(_)), "got {outcome:?}");
    }

    #[test]
    fn caps_deeply_nested_expressions_before_parsing() {
        let nested = format!("fn f() {{ let _ = {}1{}; }}\n", "(".repeat(600), ")".repeat(600));
        let outcome = RustExtractor.extract(
            StructureLanguage::Rust,
            nested.as_bytes(),
            &ExtractionLimits::default(),
        );
        assert!(matches!(outcome, FileOutcome::Capped(_)), "got {outcome:?}");
    }

    #[test]
    fn worker_reuses_parser_thread_matching_fresh_extraction() {
        let mut worker = super::RustParserWorker::default();
        let limits = ExtractionLimits::default();
        let mut buf = Vec::new();

        for i in 0..8 {
            let src = format!("use std::fmt;\npub fn item_{i}() -> usize {{ {i} }}\n");
            buf.clear();
            buf.extend_from_slice(src.as_bytes());
            let worker_outcome = worker.extract_owned(StructureLanguage::Rust, &mut buf, &limits);
            let fresh_outcome =
                RustExtractor.extract(StructureLanguage::Rust, src.as_bytes(), &limits);
            assert_eq!(worker_outcome, fresh_outcome, "mismatch at iter {i}");
            assert!(!buf.is_empty(), "worker must return source buffer for reuse");
        }

        // Syntax error leaves the worker usable for subsequent valid files.
        buf.clear();
        buf.extend_from_slice(b"fn broken( {");
        let err = worker.extract_owned(StructureLanguage::Rust, &mut buf, &limits);
        assert!(matches!(err, FileOutcome::ParseError(_)));

        buf.clear();
        buf.extend_from_slice(b"pub fn after_error() {}\n");
        let ok = worker.extract_owned(StructureLanguage::Rust, &mut buf, &limits);
        assert_eq!(
            ok,
            RustExtractor.extract(StructureLanguage::Rust, b"pub fn after_error() {}\n", &limits)
        );
    }

    #[test]
    fn parser_thread_keeps_no_source_between_files() {
        // `proc-macro2` positions every span in a thread-local table of all the source the
        // thread has tokenized, so a new source's first token starts where that table ends.
        // A job must leave the table empty, or the long-lived helper keeps every file.
        let limits = ExtractionLimits::default();
        for i in 0..3 {
            let src = format!("pub fn item_{i}() {{}}\n{}", "// padding\n".repeat(100));
            let job = super::RustParseJob {
                language: StructureLanguage::Rust,
                source: src.into_bytes(),
                limits,
            };
            assert!(matches!(super::parse_job(&job), FileOutcome::Admitted(_)), "file {i}");
            let next: proc_macro2::TokenStream = "next".parse().expect("tokenize");
            let first = next.into_iter().next().expect("one token");
            assert_eq!(format!("{:?}", first.span()), "bytes(1..5)", "after file {i}");
            proc_macro2::extra::invalidate_current_thread_spans();
        }
    }
}
