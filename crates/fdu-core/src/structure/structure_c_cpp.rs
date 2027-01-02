//! C and C++ code-structure extractor (in-tree pure-Rust preprocessor-aware parser).
//!
//! Handles C (C89 through C23) and C++ (C++11 through C++23) together in one zero-dependency,
//! safe-Rust pass behind the `structure` build feature, sharing [`super::structure_c_lex`]
//! with the `.h` header disambiguator. Preserves exact original byte offsets across backslash
//! line splices, `//` and `/* ... */` comments, normal/prefixed/raw strings, character literals
//! vs C++14 digit separators, `#include` and C++20 `import` edges, `#define` macros, `#if 0`
//! dead-code skipping, and `#ifdef`/`#else`/`#endif` brace reconciliation.

mod c_cpp_declarator;

use std::borrow::Cow;
use std::collections::HashSet;

use super::structure_c_lex::{
    CppGuardKind, Lexed, MAX_NESTING_DEPTH, Token, TokenKind, lex_c_cpp, token_text,
};
use super::{
    ByteSpan, EntityKind, ExtractionLimits, FileOutcome, FileStructure, LineIndex,
    MAX_FILE_RELATION_TARGET_BYTES, RelationKind, StructureEntity, StructureExtractor,
    StructureLanguage, StructureRelation, decode_utf8, enforce_per_file_limits,
};

/// In-tree pure-Rust declaration and relationship extractor for C and C++.
pub(super) struct CCppExtractor;

impl StructureExtractor for CCppExtractor {
    fn id(&self) -> &'static str {
        "fdu-c-cpp"
    }

    fn version(&self) -> u16 {
        1
    }

    fn languages(&self) -> &'static [StructureLanguage] {
        &[StructureLanguage::C, StructureLanguage::Cpp]
    }

    fn extract(
        &self,
        language: StructureLanguage,
        source: &[u8],
        limits: &ExtractionLimits,
    ) -> FileOutcome {
        if !matches!(language, StructureLanguage::C | StructureLanguage::Cpp) {
            return FileOutcome::Inapplicable;
        }
        if source.len() > limits.max_file_bytes {
            return FileOutcome::Capped(format!(
                "file size {} bytes exceeds max_file_bytes ({})",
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
        let is_cpp = matches!(language, StructureLanguage::Cpp);
        let lexed = match lex_c_cpp(is_cpp, text) {
            Ok(lexed) => lexed,
            Err(outcome) => return outcome,
        };
        let line_idx = LineIndex::new(source);
        let mut parser = CParser::new(language, text, &lexed, &line_idx, *limits);
        if let Err(outcome) = parser.parse_all() {
            return outcome;
        }
        if let Err(outcome) = enforce_per_file_limits(&parser.entities, &parser.relations, limits) {
            return outcome;
        }
        FileOutcome::Admitted(FileStructure::new(language, parser.entities, parser.relations))
    }
}

// ---------------------------------------------------------------------------
// Shared Parser Primitives
// ---------------------------------------------------------------------------

fn nesting_cap_err() -> FileOutcome {
    FileOutcome::Capped(format!(
        "source exceeded maximum C/C++ nesting depth ({MAX_NESTING_DEPTH})"
    ))
}

const FNV_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0100_0000_01b3;

fn hash_extend(mut h: u64, bytes: &[u8]) -> u64 {
    for &b in bytes {
        h ^= u64::from(b);
        h = h.wrapping_mul(FNV_PRIME);
    }
    h
}

fn hash_name(s: &str) -> u64 {
    hash_extend(FNV_OFFSET_BASIS, s.as_bytes())
}

#[derive(Clone, Copy, Default)]
struct DepthTracker {
    delim: usize,
    angle: usize,
}

impl DepthTracker {
    const fn at_top(self) -> bool {
        self.delim == 0 && self.angle == 0
    }

    fn step_delim(&mut self, kind: TokenKind, scope_depth: usize) -> Result<(), FileOutcome> {
        match kind {
            TokenKind::LParen | TokenKind::LBracket | TokenKind::LBrace => {
                self.delim += 1;
                if scope_depth.saturating_add(self.delim) > MAX_NESTING_DEPTH {
                    return Err(nesting_cap_err());
                }
            }
            TokenKind::RParen | TokenKind::RBracket | TokenKind::RBrace => {
                self.delim = self.delim.saturating_sub(1);
            }
            _ => {}
        }
        Ok(())
    }

    fn step_angle(&mut self, kind: TokenKind) -> Result<(), FileOutcome> {
        if self.delim != 0 {
            return Ok(());
        }
        match kind {
            TokenKind::LAngle => {
                self.angle += 1;
                if self.angle > MAX_NESTING_DEPTH {
                    return Err(nesting_cap_err());
                }
            }
            TokenKind::RAngle => self.angle = self.angle.saturating_sub(1),
            TokenKind::RShift => self.angle = self.angle.saturating_sub(2),
            _ => {}
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ScopeKind {
    Namespace,
    Transparent,
    Class,
    Struct,
    Union,
    Enum,
}

impl ScopeKind {
    const fn is_record(self) -> bool {
        matches!(self, Self::Class | Self::Struct | Self::Union)
    }
}

#[derive(Clone, Copy)]
struct PendingTypedef {
    start_byte: usize,
    /// When `Some(idx)`, this was an anonymous `typedef struct/union/enum { ... } Name;`
    /// whose entity name and span will be filled from the trailing typedef alias.
    anon_entity_idx: Option<usize>,
    /// Index into `CParser::relations` recorded right before any relations referencing
    /// `anon_entity_idx` were emitted, enabling O(1) tail cleanup (`#528` D1).
    relations_len_before: usize,
}

/// Zero-lookahead rollback checkpoint for an anonymous inner `struct { ... }` / `union { ... }`
/// inside an enclosing record (`#528` B2 #2 & C7a).
#[derive(Clone, Copy)]
struct AnonRollback {
    entities_len_before: usize,
    relations_len_before: usize,
}

struct Scope {
    kind: ScopeKind,
    entity_idx: Option<usize>,
    type_name: Option<String>,
    access: Option<&'static str>,
    pending_typedef: Option<PendingTypedef>,
    anon_rollback: Option<AnonRollback>,
    nested_ns_entities: Vec<usize>,
    decl_start: usize,
    decl_specs: DeclSpecs,
}

#[derive(Clone, Copy)]
struct PreprocBranch {
    depth_at_if: usize,
    cpp_guard: CppGuardKind,
}

#[derive(Clone, Copy)]
struct BodyPpFrame {
    depth_at_if: usize,
    pb_depth_at_if: usize,
    first_branch_depth: Option<usize>,
    first_branch_pb_depth: Option<usize>,
    cpp_guard: CppGuardKind,
    arm_was_skipped: bool,
}

/// Compact 16-bit declaration-specifier bitflags (`Copy`, zero heap overhead).
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
struct DeclSpecs(u16);

impl DeclSpecs {
    const TYPEDEF: u16 = 1 << 0;
    const TEMPLATE: u16 = 1 << 1;
    const EXPLICIT_INST: u16 = 1 << 2;
    const STATIC: u16 = 1 << 3;
    const INLINE: u16 = 1 << 4;
    const EXTERN: u16 = 1 << 5;
    const CONST: u16 = 1 << 6;
    const CONSTEXPR: u16 = 1 << 7;
    const CONSTEVAL: u16 = 1 << 8;
    const CONSTINIT: u16 = 1 << 9;
    const VIRTUAL: u16 = 1 << 10;
    const EXPLICIT: u16 = 1 << 11;
    const MUTABLE: u16 = 1 << 12;
    const EXPORT: u16 = 1 << 13;
    const FRIEND: u16 = 1 << 14;
    /// Set when a leading inline `struct`/`union`/`enum` definition supplies the return type
    /// of a trailing declarator (e.g. `struct S { int x; } make_s(void);`).
    const INLINE_TYPE_PREFIX: u16 = 1 << 15;

    const fn has(self, flag: u16) -> bool {
        (self.0 & flag) != 0
    }

    fn set(&mut self, flag: u16) {
        self.0 |= flag;
    }

    const fn any(self) -> bool {
        self.0 != 0
    }

    const fn any_except_export(self) -> bool {
        (self.0 & !Self::EXPORT) != 0
    }

    const fn has_const_qualifier(self) -> bool {
        (self.0 & (Self::CONST | Self::CONSTEXPR | Self::CONSTEVAL | Self::CONSTINIT)) != 0
    }

    const fn for_post_record_tail(self) -> Self {
        let kept = self.0 & !(Self::TYPEDEF | Self::TEMPLATE | Self::EXPLICIT_INST | Self::FRIEND);
        Self(kept | Self::INLINE_TYPE_PREFIX)
    }
}

struct CParser<'a> {
    language: StructureLanguage,
    text: &'a str,
    tokens: &'a [Token],
    includes: &'a [String],
    define_name_spans: &'a [(u32, u32)],
    line_idx: &'a LineIndex,
    limits: ExtractionLimits,
    pos: usize,
    scopes: Vec<Scope>,
    pp_branches: Vec<PreprocBranch>,
    known_namespaces: HashSet<u64>,
    known_records: HashSet<u64>,
    entities: Vec<StructureEntity>,
    relations: Vec<StructureRelation>,
    relation_target_bytes: usize,
}

impl<'a> CParser<'a> {
    fn new(
        language: StructureLanguage,
        text: &'a str,
        lexed: &'a Lexed,
        line_idx: &'a LineIndex,
        limits: ExtractionLimits,
    ) -> Self {
        Self {
            language,
            text,
            tokens: &lexed.tokens,
            includes: &lexed.includes,
            define_name_spans: &lexed.define_name_spans,
            line_idx,
            limits,
            pos: 0,
            scopes: Vec::new(),
            pp_branches: Vec::new(),
            known_namespaces: HashSet::new(),
            known_records: HashSet::new(),
            entities: Vec::new(),
            relations: Vec::new(),
            relation_target_bytes: 0,
        }
    }

    const fn is_cpp(&self) -> bool {
        matches!(self.language, StructureLanguage::Cpp)
    }

    fn peek(&self) -> Option<Token> {
        self.tokens.get(self.pos).copied()
    }

    fn peek_at(&self, offset: usize) -> Option<Token> {
        self.tokens.get(self.pos + offset).copied()
    }

    fn text_of(&self, tok: Token) -> Cow<'a, str> {
        token_text(self.text, tok.span())
    }

    fn is_ident(&self, tok: Token, expected: &str) -> bool {
        tok.kind() == TokenKind::Ident && self.text_of(tok).as_ref() == expected
    }

    fn current_parent(&self) -> Option<usize> {
        self.scopes.iter().rev().find_map(|s| s.entity_idx)
    }

    fn current_scope(&self) -> Option<&Scope> {
        self.scopes.last()
    }

    fn in_record(&self) -> bool {
        self.scopes
            .iter()
            .rev()
            .find(|s| s.kind != ScopeKind::Transparent)
            .is_some_and(|s| s.kind.is_record())
    }

    fn enclosing_record_type_name(&self) -> Option<&str> {
        self.scopes
            .iter()
            .rev()
            .find(|s| s.kind != ScopeKind::Transparent)
            .filter(|s| s.kind.is_record())
            .and_then(|s| s.type_name.as_deref())
    }

    fn enclosing_record_access(&self) -> Option<&'static str> {
        if !self.is_cpp() {
            return None;
        }
        self.scopes
            .iter()
            .rev()
            .find(|s| s.kind != ScopeKind::Transparent)
            .filter(|s| s.kind.is_record())
            .and_then(|s| s.access)
    }

    fn remaining_entity_budget(&self) -> usize {
        self.limits.max_entities_per_file.saturating_sub(self.entities.len())
    }

    fn entity_cap_err(&self) -> FileOutcome {
        FileOutcome::Capped(format!(
            "file exceeded max_entities_per_file ({})",
            self.limits.max_entities_per_file
        ))
    }

    fn push_scope(&mut self, scope: Scope) -> Result<(), FileOutcome> {
        if self.scopes.len() >= MAX_NESTING_DEPTH {
            return Err(nesting_cap_err());
        }
        self.scopes.push(scope);
        Ok(())
    }

    fn push_pp_branch(&mut self, branch: PreprocBranch) -> Result<(), FileOutcome> {
        if self.pp_branches.len() >= MAX_NESTING_DEPTH {
            return Err(nesting_cap_err());
        }
        self.pp_branches.push(branch);
        Ok(())
    }

    fn push_entity(&mut self, entity: StructureEntity) -> Result<usize, FileOutcome> {
        if self.entities.len() >= self.limits.max_entities_per_file {
            return Err(self.entity_cap_err());
        }
        let idx = self.entities.len();
        self.entities.push(entity);
        Ok(idx)
    }

    fn push_relation(&mut self, rel: StructureRelation) -> Result<(), FileOutcome> {
        if self.relations.len() >= self.limits.max_relations_per_file {
            return Err(FileOutcome::Capped(format!(
                "file exceeded max_relations_per_file ({})",
                self.limits.max_relations_per_file
            )));
        }
        let next_bytes = self.relation_target_bytes.saturating_add(rel.target.len());
        if next_bytes > MAX_FILE_RELATION_TARGET_BYTES {
            return Err(FileOutcome::Capped(format!(
                "file relation targets exceeded per-file byte limit ({MAX_FILE_RELATION_TARGET_BYTES})"
            )));
        }
        self.relation_target_bytes = next_bytes;
        self.relations.push(rel);
        Ok(())
    }

    /// Whether a `__cplusplus` conditional arm is unconditionally dead in the active dialect.
    const fn should_skip_guard(&self, guard: CppGuardKind) -> bool {
        if self.is_cpp() { matches!(guard, CppGuardKind::Negative) } else { guard.is_positive() }
    }

    /// Compute the guard polarity of the `#else` branch given the preceding arm's guard.
    const fn else_guard(prev: CppGuardKind) -> CppGuardKind {
        match prev {
            CppGuardKind::Negative => CppGuardKind::Positive,
            CppGuardKind::Positive => CppGuardKind::Negative,
            CppGuardKind::PositiveVersion | CppGuardKind::None => CppGuardKind::None,
        }
    }

    fn parse_all(&mut self) -> Result<(), FileOutcome> {
        while let Some(tok) = self.peek() {
            if self.current_scope().is_some_and(|s| s.kind == ScopeKind::Enum) {
                self.parse_enum_step()?;
                continue;
            }
            if self.try_handle_preproc(tok)? {
                continue;
            }
            match tok.kind() {
                TokenKind::RBrace => {
                    self.handle_close_brace(tok)?;
                }
                TokenKind::Semi => {
                    self.pos += 1;
                }
                TokenKind::LBrace => {
                    let _ = self.skip_function_body()?;
                }
                _ => {
                    if self.is_cpp() && self.in_record() && self.try_consume_access_specifier() {
                        continue;
                    }
                    let before = self.pos;
                    self.parse_declaration()?;
                    if self.pos == before {
                        self.pos += 1;
                    }
                }
            }
        }
        if !self.scopes.is_empty() {
            return Err(FileOutcome::ParseError(
                "unterminated scope block at end of file".to_owned(),
            ));
        }
        Ok(())
    }

    fn try_handle_preproc(&mut self, tok: Token) -> Result<bool, FileOutcome> {
        match tok.kind() {
            TokenKind::PreprocInclude(idx) => {
                if let Some(target) = self.includes.get(idx as usize) {
                    self.push_relation(StructureRelation {
                        kind: RelationKind::Imports,
                        source: None,
                        target: target.clone(),
                        byte_span: tok.span(),
                    })?;
                }
                self.pos += 1;
                Ok(true)
            }
            TokenKind::PreprocDefineObj(idx) | TokenKind::PreprocDefineFn(idx) => {
                let kind = if matches!(tok.kind(), TokenKind::PreprocDefineFn(_)) {
                    EntityKind::Function
                } else {
                    EntityKind::Constant
                };
                if let Some(&(s, e)) = self.define_name_spans.get(idx as usize) {
                    let name_span = ByteSpan::new(s as usize, e as usize);
                    let name = token_text(self.text, name_span).into_owned();
                    if !name.is_empty() {
                        self.push_entity(StructureEntity {
                            kind,
                            name,
                            parent: None,
                            byte_span: tok.span(),
                            name_span,
                            line_span: self.line_idx.line_span(tok.span()),
                            modifiers: vec!["macro".to_owned()],
                        })?;
                    }
                }
                self.pos += 1;
                Ok(true)
            }
            TokenKind::PreprocIf { cpp_guard } => {
                self.push_pp_branch(PreprocBranch { depth_at_if: self.scopes.len(), cpp_guard })?;
                self.pos += 1;
                if self.should_skip_guard(cpp_guard) {
                    self.skip_preproc_arm_to_sibling_or_endif();
                }
                Ok(true)
            }
            TokenKind::PreprocElif { cpp_guard } => {
                self.pos += 1;
                if let Some(branch) = self.pp_branches.last_mut() {
                    // Reconcile both split-opening AND split-closing `#ifdef` arms (`#528` B1 #1).
                    if self.scopes.len() != branch.depth_at_if {
                        self.skip_preproc_branch_to_endif();
                        self.pp_branches.pop();
                        return Ok(true);
                    }
                    branch.cpp_guard = cpp_guard;
                }
                if self.should_skip_guard(cpp_guard) {
                    self.skip_preproc_arm_to_sibling_or_endif();
                }
                Ok(true)
            }
            TokenKind::PreprocElse => {
                self.pos += 1;
                let mut skip_else = false;
                if let Some(branch) = self.pp_branches.last_mut() {
                    if self.scopes.len() != branch.depth_at_if {
                        self.skip_preproc_branch_to_endif();
                        self.pp_branches.pop();
                        return Ok(true);
                    }
                    let next_guard = Self::else_guard(branch.cpp_guard);
                    branch.cpp_guard = next_guard;
                    skip_else = self.should_skip_guard(next_guard);
                }
                if skip_else {
                    self.skip_preproc_arm_to_sibling_or_endif();
                }
                Ok(true)
            }
            TokenKind::PreprocEndif => {
                self.pp_branches.pop();
                self.pos += 1;
                Ok(true)
            }
            TokenKind::PreprocError => {
                self.pos += 1;
                Ok(true)
            }
            _ => Ok(false),
        }
    }

    fn drain_preproc(&mut self) -> Result<bool, FileOutcome> {
        let mut saw_branch_switch = false;
        while let Some(tok) = self.peek() {
            if tok.kind().is_preproc() {
                if matches!(tok.kind(), TokenKind::PreprocElse | TokenKind::PreprocElif { .. }) {
                    saw_branch_switch = true;
                }
                self.try_handle_preproc(tok)?;
            } else {
                break;
            }
        }
        Ok(saw_branch_switch)
    }

    fn skip_preproc_arm_to_sibling_or_endif(&mut self) {
        self.skip_preproc(true);
    }

    fn skip_preproc_branch_to_endif(&mut self) {
        self.skip_preproc(false);
    }

    fn skip_preproc(&mut self, stop_at_sibling: bool) {
        let mut nested = 0usize;
        while let Some(tok) = self.peek() {
            match tok.kind() {
                TokenKind::PreprocIf { .. } => {
                    nested += 1;
                    self.pos += 1;
                }
                TokenKind::PreprocEndif => {
                    if nested == 0 {
                        if !stop_at_sibling {
                            self.pos += 1;
                        }
                        return;
                    }
                    nested -= 1;
                    self.pos += 1;
                }
                TokenKind::PreprocElif { .. } | TokenKind::PreprocElse
                    if stop_at_sibling && nested == 0 =>
                {
                    return;
                }
                _ => self.pos += 1,
            }
        }
    }

    fn handle_close_brace(&mut self, close_tok: Token) -> Result<(), FileOutcome> {
        self.pos += 1;
        let Some(scope) = self.scopes.pop() else {
            return Ok(());
        };
        let end_byte = close_tok.span().end;

        // Nested C++17 namespace chain (`namespace a::b::c { ... }`).
        if !scope.nested_ns_entities.is_empty() {
            for idx in &scope.nested_ns_entities {
                if let Some(ent) = self.entities.get_mut(*idx) {
                    ent.byte_span.end = end_byte;
                    ent.line_span = self.line_idx.line_span(ent.byte_span);
                }
            }
            return Ok(());
        }

        // Anonymous inner record inside an outer record (`struct { int x; } __attribute__((packed));`
        // vs `struct { int x; } inner;`): zero-lookahead O(N) promotion or rollback (`#528` B2 #2 & C7a).
        if let Some(rollback) = scope.anon_rollback {
            self.skip_attributes()?;
            match self.peek().map(Token::kind) {
                Some(TokenKind::Semi) => {
                    self.pos += 1;
                    return Ok(());
                }
                Some(TokenKind::RBrace) | None => {
                    return Ok(());
                }
                _ => {
                    self.rollback_anon_inner_record(rollback);
                    let _ = self.consume_post_record_tail(scope.decl_start, scope.decl_specs)?;
                    return Ok(());
                }
            }
        }

        // Typedef-wrapped record or enum (`typedef struct { ... } Alias;`).
        if let Some(pending) = scope.pending_typedef {
            let semi_end =
                self.parse_typedef_declarators(pending.start_byte, Some(pending), end_byte)?;
            if let Some(idx) = scope.entity_idx
                && let Some(ent) = self.entities.get_mut(idx)
            {
                ent.byte_span.end = semi_end;
                ent.line_span = self.line_idx.line_span(ent.byte_span);
            }
            return Ok(());
        }

        // Plain record or enum definition (`struct S { ... };`, `struct Inner { ... } make();`).
        if scope.kind.is_record() || scope.kind == ScopeKind::Enum {
            if let Some(idx) = scope.entity_idx
                && let Some(ent) = self.entities.get_mut(idx)
            {
                ent.byte_span.end = end_byte;
                ent.line_span = self.line_idx.line_span(ent.byte_span);
            }
            if let Some(semi_end) =
                self.consume_post_record_tail(scope.decl_start, scope.decl_specs)?
                && let Some(idx) = scope.entity_idx
                && let Some(ent) = self.entities.get_mut(idx)
            {
                ent.byte_span.end = semi_end;
                ent.line_span = self.line_idx.line_span(ent.byte_span);
            }
            return Ok(());
        }

        if let Some(idx) = scope.entity_idx
            && let Some(ent) = self.entities.get_mut(idx)
        {
            ent.byte_span.end = end_byte;
            ent.line_span = self.line_idx.line_span(ent.byte_span);
        }
        Ok(())
    }

    /// Roll back tentatively promoted entities emitted inside a named-field anonymous inner
    /// record (`struct { int x; } inner;`), preserving file-scoped `#define` macros and `#include`s.
    fn rollback_anon_inner_record(&mut self, rollback: AnonRollback) {
        let ent_floor = rollback.entities_len_before;
        if ent_floor < self.entities.len() {
            let mut write = ent_floor;
            for read in ent_floor..self.entities.len() {
                let keep_macro = self.entities[read].parent.is_none()
                    && self.entities[read].modifiers.iter().any(|m| m == "macro");
                if keep_macro {
                    if write != read {
                        self.entities.swap(write, read);
                    }
                    write += 1;
                }
            }
            self.entities.truncate(write);
        }
        let rel_floor = rollback.relations_len_before;
        if rel_floor < self.relations.len() {
            let mut removed_bytes = 0usize;
            let mut write = rel_floor;
            for read in rel_floor..self.relations.len() {
                let drop_rel = self.relations[read].source.is_some_and(|src| src >= ent_floor);
                if drop_rel {
                    removed_bytes = removed_bytes.saturating_add(self.relations[read].target.len());
                } else {
                    if write != read {
                        self.relations.swap(write, read);
                    }
                    write += 1;
                }
            }
            self.relations.truncate(write);
            self.relation_target_bytes = self.relation_target_bytes.saturating_sub(removed_bytes);
        }
    }

    fn consume_post_record_tail(
        &mut self,
        record_decl_start: usize,
        record_specs: DeclSpecs,
    ) -> Result<Option<usize>, FileOutcome> {
        self.skip_attributes()?;
        if let Some(tok) = self.peek()
            && tok.kind() == TokenKind::Semi
        {
            self.pos += 1;
            return Ok(Some(tok.span().end));
        }
        // Handle trailing fields, methods, functions, or constants in both record and
        // file/namespace scopes while preserving full leading `DeclSpecs` (`#528` B4).
        if let Some(tok) = self.peek()
            && tok.kind() != TokenKind::RBrace
            && !tok.kind().is_preproc()
        {
            self.parse_declarator_statement(
                record_decl_start,
                record_specs.for_post_record_tail(),
            )?;
            // Do not stretch the record's own `byte_span` across a trailing method/function body.
            return Ok(None);
        }
        Ok(None)
    }

    /// Unified comma-separated `typedef` declarator parser for both plain `typedef int A, B;`
    /// and record/enum `typedef struct { ... } A, B;` (`#528` B10 #3, D1, D3).
    fn parse_typedef_declarators(
        &mut self,
        decl_start: usize,
        pending: Option<PendingTypedef>,
        fallback_end: usize,
    ) -> Result<usize, FileOutcome> {
        let mut aliases: Vec<(String, ByteSpan)> = Vec::new();
        let alias_budget = self
            .remaining_entity_budget()
            .saturating_add(usize::from(pending.and_then(|p| p.anon_entity_idx).is_some()));
        let mut active: Vec<usize> = Vec::new();
        let mut tracker = DepthTracker::default();
        let mut semi_end: Option<usize> = None;

        while let Some(tok) = self.peek() {
            let kind = tok.kind();
            if kind.is_preproc() {
                self.try_handle_preproc(tok)?;
                continue;
            }
            if tracker.at_top() {
                match kind {
                    TokenKind::Comma => {
                        if let Some(pair) = self.extract_declarator_name(&active) {
                            if aliases.len() >= alias_budget {
                                return Err(self.entity_cap_err());
                            }
                            aliases.push(pair);
                        }
                        active.clear();
                        self.pos += 1;
                        continue;
                    }
                    TokenKind::Semi => {
                        if let Some(pair) = self.extract_declarator_name(&active) {
                            if aliases.len() >= alias_budget {
                                return Err(self.entity_cap_err());
                            }
                            aliases.push(pair);
                        }
                        semi_end = Some(tok.span().end);
                        self.pos += 1;
                        break;
                    }
                    TokenKind::RBrace => {
                        if let Some(pair) = self.extract_declarator_name(&active) {
                            if aliases.len() >= alias_budget {
                                return Err(self.entity_cap_err());
                            }
                            aliases.push(pair);
                        }
                        semi_end =
                            Some(if pending.is_some() { fallback_end } else { tok.span().start });
                        break;
                    }
                    _ => {}
                }
            }
            active.push(self.pos);
            match kind {
                TokenKind::LParen
                | TokenKind::LBracket
                | TokenKind::LBrace
                | TokenKind::RParen
                | TokenKind::RBracket
                | TokenKind::RBrace => {
                    tracker.step_delim(kind, self.scopes.len())?;
                }
                TokenKind::LAngle | TokenKind::RAngle | TokenKind::RShift if tracker.delim == 0 => {
                    tracker.step_angle(kind)?;
                }
                _ => {}
            }
            self.pos += 1;
        }

        let Some(end_byte) = semi_end else {
            return Err(FileOutcome::ParseError(
                "unterminated typedef declaration at end of file".to_owned(),
            ));
        };

        let parent = self.current_parent();
        let access = self.enclosing_record_access();
        let mut iter = aliases.into_iter();
        if let Some(p) = pending
            && let Some(anon_idx) = p.anon_entity_idx
        {
            if let Some((first_name, first_span)) = iter.next() {
                if let Some(ent) = self.entities.get_mut(anon_idx) {
                    ent.name = first_name;
                    ent.name_span = first_span;
                    ent.byte_span = ByteSpan::new(decl_start, end_byte);
                    ent.line_span = self.line_idx.line_span(ent.byte_span);
                }
            } else if anon_idx + 1 == self.entities.len() {
                self.entities.pop();
                // O(1) amortized tail cleanup over only `relations_len_before..` (`#528` D1).
                let floor = p.relations_len_before.min(self.relations.len());
                let mut removed_bytes = 0usize;
                let mut write = floor;
                for read in floor..self.relations.len() {
                    if self.relations[read].source == Some(anon_idx) {
                        removed_bytes =
                            removed_bytes.saturating_add(self.relations[read].target.len());
                    } else {
                        if write != read {
                            self.relations.swap(write, read);
                        }
                        write += 1;
                    }
                }
                self.relations.truncate(write);
                self.relation_target_bytes =
                    self.relation_target_bytes.saturating_sub(removed_bytes);
            } else if let Some(ent) = self.entities.get_mut(anon_idx) {
                "<anonymous>".clone_into(&mut ent.name);
            }
        }

        for (alias_name, alias_span) in iter {
            let mut modifiers = vec!["typedef".to_owned()];
            if let Some(acc) = access {
                modifiers.push(acc.to_owned());
            }
            let span = ByteSpan::new(decl_start, end_byte);
            self.push_entity(StructureEntity {
                kind: EntityKind::TypeAlias,
                name: alias_name,
                parent,
                byte_span: span,
                name_span: alias_span,
                line_span: self.line_idx.line_span(span),
                modifiers,
            })?;
        }
        Ok(end_byte)
    }

    fn parse_enum_step(&mut self) -> Result<(), FileOutcome> {
        let Some(tok) = self.peek() else {
            return Ok(());
        };
        if self.try_handle_preproc(tok)? {
            return Ok(());
        }
        if tok.kind() == TokenKind::RBrace {
            return self.handle_close_brace(tok);
        }
        if matches!(tok.kind(), TokenKind::Comma | TokenKind::Semi) {
            self.pos += 1;
            return Ok(());
        }
        self.skip_attributes()?;
        let Some(name_tok) = self.peek() else {
            return Ok(());
        };
        if name_tok.kind() != TokenKind::Ident {
            self.pos += 1;
            return Ok(());
        }
        let name = self.text_of(name_tok).into_owned();
        let name_span = name_tok.span();
        self.pos += 1;

        // Skip optional attributes and `= initializer` up to `,` or `}`, handling inline
        // `#ifdef` expression continuations and `#include`/`#define` directives (`#528` B10 #2).
        let mut end_byte = name_span.end;
        let mut tracker = DepthTracker::default();
        while let Some(t) = self.peek() {
            let kind = t.kind();
            if tracker.delim == 0 && matches!(kind, TokenKind::Comma | TokenKind::RBrace) {
                break;
            }
            if kind.is_preproc() {
                let is_branch_switch =
                    matches!(kind, TokenKind::PreprocElse | TokenKind::PreprocElif { .. });
                self.try_handle_preproc(t)?;
                // If `#else`/`#elif` at depth 0 introduces a distinct enumerator (`Ident` followed
                // by `=`, `,`, or `}`), end the previous enumerator cleanly rather than swallowing it.
                if tracker.delim == 0
                    && is_branch_switch
                    && self.peek().is_some_and(|n| n.kind() == TokenKind::Ident)
                    && self.peek_at(1).is_some_and(|n2| {
                        matches!(n2.kind(), TokenKind::Eq | TokenKind::Comma | TokenKind::RBrace)
                    })
                {
                    break;
                }
                continue;
            }
            tracker.step_delim(kind, self.scopes.len())?;
            end_byte = t.span().end;
            self.pos += 1;
        }
        if self.peek().is_some_and(|t| t.kind() == TokenKind::Comma) {
            self.pos += 1;
        }
        let span = ByteSpan::new(name_span.start, end_byte);
        let parent = self.current_parent();
        self.push_entity(StructureEntity {
            kind: EntityKind::Field,
            name,
            parent,
            byte_span: span,
            name_span,
            line_span: self.line_idx.line_span(span),
            modifiers: Vec::new(),
        })?;
        Ok(())
    }

    fn try_consume_access_specifier(&mut self) -> bool {
        let Some(tok) = self.peek() else {
            return false;
        };
        if tok.kind() != TokenKind::Ident {
            return false;
        }
        let text = self.text_of(tok);
        let access: Option<&'static str> = match text.as_ref() {
            "public" | "signals" | "Q_SIGNALS" => Some("public"),
            "protected" => Some("protected"),
            "private" => Some("private"),
            _ => None,
        };
        let Some(acc) = access else {
            return false;
        };
        if self.peek_at(1).is_some_and(|t| t.kind() == TokenKind::Colon) {
            self.pos += 2;
            self.set_current_record_access(acc);
            return true;
        }
        if self.peek_at(1).is_some_and(|t| {
            t.kind() == TokenKind::Ident && matches!(self.text_of(t).as_ref(), "slots" | "Q_SLOTS")
        }) && self.peek_at(2).is_some_and(|t| t.kind() == TokenKind::Colon)
        {
            self.pos += 3;
            self.set_current_record_access(acc);
            return true;
        }
        false
    }

    fn set_current_record_access(&mut self, access: &'static str) {
        if let Some(scope) = self
            .scopes
            .iter_mut()
            .rev()
            .find(|s| s.kind != ScopeKind::Transparent && s.kind.is_record())
        {
            scope.access = Some(access);
        }
    }

    fn parse_declaration(&mut self) -> Result<(), FileOutcome> {
        let mut decl_start = self.peek().map_or(0, |t| t.span().start);
        let mut specs = DeclSpecs::default();

        loop {
            self.skip_attributes()?;
            let Some(tok) = self.peek() else {
                if specs.any() {
                    return Err(FileOutcome::ParseError(
                        "unterminated declaration at end of file".to_owned(),
                    ));
                }
                return Ok(());
            };
            if tok.kind() != TokenKind::Ident {
                break;
            }
            let word = self.text_of(tok);
            let is_cpp = self.is_cpp();
            match word.as_ref() {
                "template"
                    if is_cpp || self.peek_at(1).is_some_and(|t| t.kind() == TokenKind::LAngle) =>
                {
                    self.pos += 1;
                    if self.peek().is_some_and(|t| t.kind() == TokenKind::LAngle) {
                        specs.set(DeclSpecs::TEMPLATE);
                        self.skip_angle_brackets()?;
                        self.skip_requires_clause()?;
                    } else {
                        specs.set(DeclSpecs::EXPLICIT_INST);
                    }
                }
                "extern" => {
                    self.pos += 1;
                    specs.set(DeclSpecs::EXTERN);
                    if self.peek().is_some_and(|t| t.kind() == TokenKind::StringLit) {
                        self.pos += 1;
                        if self.peek().is_some_and(|t| t.kind() == TokenKind::LBrace) {
                            self.pos += 1;
                            self.push_transparent_scope(decl_start)?;
                            return Ok(());
                        }
                    }
                }
                "export" if is_cpp => {
                    self.pos += 1;
                    specs.set(DeclSpecs::EXPORT);
                    if self.peek().is_some_and(|t| t.kind() == TokenKind::LBrace) {
                        self.pos += 1;
                        self.push_transparent_scope(decl_start)?;
                        return Ok(());
                    }
                }
                "typedef" => {
                    specs.set(DeclSpecs::TYPEDEF);
                    self.pos += 1;
                }
                "static" => {
                    specs.set(DeclSpecs::STATIC);
                    self.pos += 1;
                }
                "inline" | "__inline" | "__inline__" | "__forceinline" => {
                    specs.set(DeclSpecs::INLINE);
                    self.pos += 1;
                }
                "const" | "__const" => {
                    specs.set(DeclSpecs::CONST);
                    self.pos += 1;
                }
                "constexpr" => {
                    specs.set(DeclSpecs::CONSTEXPR);
                    self.pos += 1;
                }
                "consteval" if is_cpp => {
                    specs.set(DeclSpecs::CONSTEVAL);
                    self.pos += 1;
                }
                "constinit" if is_cpp => {
                    specs.set(DeclSpecs::CONSTINIT);
                    self.pos += 1;
                }
                "virtual" if is_cpp => {
                    specs.set(DeclSpecs::VIRTUAL);
                    self.pos += 1;
                }
                "explicit" if is_cpp => {
                    specs.set(DeclSpecs::EXPLICIT);
                    self.pos += 1;
                    if self.peek().is_some_and(|t| t.kind() == TokenKind::LParen) {
                        self.skip_balanced(TokenKind::LParen, TokenKind::RParen)?;
                    }
                }
                "mutable" if is_cpp => {
                    specs.set(DeclSpecs::MUTABLE);
                    self.pos += 1;
                }
                "friend" if is_cpp => {
                    specs.set(DeclSpecs::FRIEND);
                    self.pos += 1;
                }
                "_Atomic" => {
                    self.pos += 1;
                    if self.peek().is_some_and(|t| t.kind() == TokenKind::LParen) {
                        self.skip_balanced(TokenKind::LParen, TokenKind::RParen)?;
                        specs.set(DeclSpecs::INLINE_TYPE_PREFIX);
                    }
                }
                "volatile" | "register" | "thread_local" | "_Thread_local" | "__thread"
                | "_Noreturn" => {
                    self.pos += 1;
                }
                _ if self.is_macro_prefix_before_decl_keyword() => {
                    self.pos += 1;
                    if self.peek().is_some_and(|t| t.kind() == TokenKind::LParen) {
                        self.skip_balanced(TokenKind::LParen, TokenKind::RParen)?;
                    }
                    if !specs.any()
                        && let Some(next_tok) = self.peek()
                        && next_tok.line_start
                    {
                        decl_start = next_tok.span().start;
                    }
                }
                _ if !specs.any() && self.is_standalone_macro_before_decl() => {
                    self.pos += 1;
                    if self.peek().is_some_and(|t| t.kind() == TokenKind::LParen) {
                        self.skip_balanced(TokenKind::LParen, TokenKind::RParen)?;
                    }
                    return Ok(());
                }
                _ => break,
            }
        }

        let Some(tok) = self.peek() else {
            if specs.any() {
                return Err(FileOutcome::ParseError(
                    "unterminated declaration at end of file".to_owned(),
                ));
            }
            return Ok(());
        };
        if tok.kind() == TokenKind::Semi {
            self.pos += 1;
            return Ok(());
        }
        if tok.kind() == TokenKind::RBrace {
            return Ok(());
        }

        // Explicit template instantiations and `friend class/struct/union/enum` fail closed on EOF (`#528` B12 #2).
        if specs.has(DeclSpecs::EXPLICIT_INST) {
            self.skip_statement_or_block(true)?;
            return Ok(());
        }
        if specs.has(DeclSpecs::FRIEND)
            && tok.kind() == TokenKind::Ident
            && matches!(self.text_of(tok).as_ref(), "class" | "struct" | "union" | "enum")
        {
            self.skip_statement_or_block(true)?;
            return Ok(());
        }

        if tok.kind() == TokenKind::Ident {
            let kw = self.text_of(tok);
            let is_cpp = self.is_cpp();
            match kw.as_ref() {
                "namespace" if is_cpp => return self.parse_namespace(decl_start, specs),
                "module"
                    if is_cpp
                        && self.scopes.is_empty()
                        && !specs.any_except_export()
                        && self.looks_like_cpp20_module() =>
                {
                    return self.parse_cpp20_module(decl_start, specs);
                }
                "import"
                    if is_cpp
                        && self.scopes.is_empty()
                        && !specs.any_except_export()
                        && self.looks_like_cpp20_import() =>
                {
                    return self.parse_cpp20_import(decl_start);
                }
                "concept" if is_cpp => return self.parse_concept(decl_start, specs),
                "using" if is_cpp => return self.parse_using(decl_start, specs),
                "static_assert" | "_Static_assert" => {
                    self.pos += 1;
                    if !self.peek().is_some_and(|t| t.kind() == TokenKind::LParen) {
                        return Err(FileOutcome::ParseError(
                            "unterminated static_assert at end of file".to_owned(),
                        ));
                    }
                    self.skip_balanced(TokenKind::LParen, TokenKind::RParen)?;
                    if self.peek().is_some_and(|t| t.kind() == TokenKind::Semi) {
                        self.pos += 1;
                        return Ok(());
                    }
                    return Err(FileOutcome::ParseError(
                        "unterminated static_assert at end of file".to_owned(),
                    ));
                }
                "class" if is_cpp => {
                    if self.try_parse_record_definition(decl_start, specs)? {
                        return Ok(());
                    }
                }
                "struct" | "union" => {
                    if self.try_parse_record_definition(decl_start, specs)? {
                        return Ok(());
                    }
                }
                "enum" if self.try_parse_enum_definition(decl_start, specs)? => {
                    return Ok(());
                }
                _ => {}
            }
        }

        if specs.has(DeclSpecs::TYPEDEF) {
            let _ = self.parse_typedef_declarators(decl_start, None, decl_start)?;
            return Ok(());
        }

        self.parse_declarator_statement(decl_start, specs)
    }

    fn push_transparent_scope(&mut self, decl_start: usize) -> Result<(), FileOutcome> {
        self.push_scope(Scope {
            kind: ScopeKind::Transparent,
            entity_idx: None,
            type_name: None,
            access: None,
            pending_typedef: None,
            anon_rollback: None,
            nested_ns_entities: Vec::new(),
            decl_start,
            decl_specs: DeclSpecs::default(),
        })
    }

    fn next_line_is_callable_decl(&self, ident_idx: usize) -> bool {
        let Some(lp) = self.tokens.get(ident_idx + 1) else {
            return false;
        };
        if lp.kind() != TokenKind::LParen {
            return false;
        }
        let Some(after) =
            self.find_matching_delim(ident_idx + 1, TokenKind::LParen, TokenKind::RParen)
        else {
            return false;
        };
        self.tokens.get(after).is_some_and(|t| {
            matches!(t.kind(), TokenKind::Semi | TokenKind::LBrace)
                || (t.kind() == TokenKind::Ident
                    && matches!(
                        self.text_of(*t).as_ref(),
                        "const"
                            | "volatile"
                            | "noexcept"
                            | "override"
                            | "final"
                            | "throw"
                            | "requires"
                    ))
        })
    }

    /// Detect inline or line-leading macro prefixes before a dialect-gated declaration keyword
    /// (`#528` A5, A7 #5).
    fn is_macro_prefix_before_decl_keyword(&self) -> bool {
        let Some(tok) = self.peek() else {
            return false;
        };
        if tok.kind() != TokenKind::Ident {
            return false;
        }
        let word = self.text_of(tok);
        let is_cpp = self.is_cpp();
        if is_dialect_keyword(word.as_ref(), is_cpp) {
            return false;
        }
        let mut next_idx = self.pos + 1;
        let had_parens = if self.tokens.get(next_idx).is_some_and(|t| t.kind() == TokenKind::LParen)
        {
            let Some(after) =
                self.find_matching_delim(next_idx, TokenKind::LParen, TokenKind::RParen)
            else {
                return false;
            };
            next_idx = after;
            true
        } else {
            false
        };
        let Some(next) = self.tokens.get(next_idx).copied() else {
            return false;
        };
        if next.kind() != TokenKind::Ident {
            return false;
        }
        let next_word = self.text_of(next);
        if is_decl_introducer(next_word.as_ref(), is_cpp) {
            return true;
        }
        let is_macro = is_macro_like_ident(word.as_ref());
        if is_macro
            && matches!(
                next_word.as_ref(),
                "static" | "inline" | "__inline" | "__inline__" | "constexpr" | "consteval"
            )
        {
            return true;
        }
        // Consecutive standalone macro lines (`FMT_BEGIN_NAMESPACE \n FMT_BEGIN_EXPORT \n enum`,
        // `FMT_PRAGMA_GCC(...) \n FMT_PRAGMA_MSVC(...)`), guarding against two-line ALL_CAPS
        // return types + ALL_CAPS prototypes (`BOOL\nGET_FLAG(void);`, `#528` A7 #5).
        if tok.line_start
            && next.line_start
            && is_macro
            && is_macro_like_ident(next_word.as_ref())
            && (had_parens || !self.next_line_is_callable_decl(next_idx))
        {
            return true;
        }
        false
    }

    /// Detect standalone semicolon-less macro lines (`FMT_END_NAMESPACE`, `PyObject_HEAD`,
    /// `WRAP_BINARY(...)`) without discarding typedef return types (`#528` A5, B6).
    fn is_standalone_macro_before_decl(&self) -> bool {
        let Some(tok) = self.peek() else {
            return false;
        };
        if !tok.line_start || tok.kind() != TokenKind::Ident {
            return false;
        }
        let word = self.text_of(tok);
        let is_cpp = self.is_cpp();
        if is_dialect_keyword(word.as_ref(), is_cpp) {
            return false;
        }
        let mut next_idx = self.pos + 1;
        let had_parens = if self.tokens.get(next_idx).is_some_and(|t| t.kind() == TokenKind::LParen)
        {
            let Some(after) =
                self.find_matching_delim(next_idx, TokenKind::LParen, TokenKind::RParen)
            else {
                return false;
            };
            next_idx = after;
            true
        } else {
            false
        };
        let is_macro = is_macro_like_ident(word.as_ref());
        let Some(next) = self.tokens.get(next_idx).copied() else {
            return is_macro;
        };
        if !next.line_start {
            return false;
        }
        // Require macro-like spelling or `(...)` before `}` or `#ifdef`/`#endif` so typedef return
        // types on their own line (`my_ret_t \n #ifdef ... \n fn();`) are never discarded (`#528` B6 #1).
        if next.kind() == TokenKind::RBrace || next.kind().is_preproc() {
            return is_macro || had_parens;
        }
        if next.kind() != TokenKind::Ident {
            return false;
        }
        let next_word = self.text_of(next);
        if is_decl_introducer(next_word.as_ref(), is_cpp)
            || (is_cpp && matches!(next_word.as_ref(), "public" | "private" | "protected"))
        {
            return true;
        }
        if (is_macro || had_parens)
            && (matches!(
                next_word.as_ref(),
                "static"
                    | "inline"
                    | "__inline"
                    | "__inline__"
                    | "const"
                    | "constexpr"
                    | "consteval"
                    | "constinit"
            ) || (is_macro
                && is_macro_like_ident(next_word.as_ref())
                && (had_parens || !self.next_line_is_callable_decl(next_idx))))
        {
            return true;
        }
        // Inside a record, skip standalone `PyObject_HEAD` / `Q_OBJECT` / `_Py_COMMON_FIELDS(...)`
        // macro lines unless a bare `!had_parens` ALL_CAPS identifier precedes a single declarator
        // (`HANDLE \n get_handle(void);` / `HANDLE \n h;`, `#528` B6 #2).
        if self.in_record() && is_macro {
            if had_parens {
                return true;
            }
            let next_starts_bare_declarator = !is_dialect_keyword(next_word.as_ref(), is_cpp)
                && self.tokens.get(next_idx + 1).is_some_and(|t| {
                    matches!(
                        t.kind(),
                        TokenKind::Semi
                            | TokenKind::Comma
                            | TokenKind::Eq
                            | TokenKind::Colon
                            | TokenKind::LBracket
                            | TokenKind::LParen
                    )
                });
            return !next_starts_bare_declarator;
        }
        false
    }

    fn find_matching_delim(
        &self,
        start: usize,
        open: TokenKind,
        close: TokenKind,
    ) -> Option<usize> {
        let mut depth = 0usize;
        let mut idx = start;
        while let Some(t) = self.tokens.get(idx) {
            if t.kind() == open {
                depth += 1;
                if depth > MAX_NESTING_DEPTH {
                    return None;
                }
            } else if t.kind() == close {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return Some(idx + 1);
                }
            }
            idx += 1;
        }
        None
    }

    fn parse_namespace(&mut self, decl_start: usize, specs: DeclSpecs) -> Result<(), FileOutcome> {
        self.pos += 1; // consume `namespace`
        self.skip_attributes()?;

        if self.peek().is_some_and(|t| t.kind() == TokenKind::LBrace) {
            self.pos += 1;
            self.push_transparent_scope(decl_start)?;
            return Ok(());
        }

        let mut segments: Vec<(String, ByteSpan, bool)> = Vec::new();
        let budget = self.remaining_entity_budget();
        loop {
            let mut seg_inline = false;
            if self.peek().is_some_and(|t| self.is_ident(t, "inline")) {
                seg_inline = true;
                self.pos += 1;
            }
            self.skip_attributes()?;
            let Some(name_tok) = self.peek().filter(|t| t.kind() == TokenKind::Ident) else {
                break;
            };
            let is_alias = self.peek_at(1).is_some_and(|t| t.kind() == TokenKind::Eq);
            if !is_alias {
                if segments.len() >= budget {
                    return Err(self.entity_cap_err());
                }
                // Enforce `MAX_NESTING_DEPTH` uniformly on C++17 `namespace a::b::...` chains (`#528` C2).
                if self.scopes.len().saturating_add(segments.len() + 1) > MAX_NESTING_DEPTH {
                    return Err(nesting_cap_err());
                }
            }
            segments.push((self.text_of(name_tok).into_owned(), name_tok.span(), seg_inline));
            self.pos += 1;
            if self.peek().is_some_and(|t| t.kind() == TokenKind::ColonColon) {
                self.pos += 1;
            } else {
                break;
            }
        }

        if self.peek().is_some_and(|t| t.kind() == TokenKind::Eq) {
            if self.skip_to_semi()?.is_none() && self.peek().is_none() {
                return Err(FileOutcome::ParseError(
                    "unterminated namespace alias at end of file".to_owned(),
                ));
            }
            return Ok(());
        }

        if self.peek().is_some_and(|t| t.kind() == TokenKind::LBrace) {
            let open_end = self.peek().map_or(decl_start, |t| t.span().end);
            self.pos += 1;
            let mut parent = self.current_parent();
            let mut created = Vec::with_capacity(segments.len());
            // Hash qualified prefixes incrementally in O(len) with 8-byte entries (`#528` C2).
            let mut qual_hash = FNV_OFFSET_BASIS;
            for (i, (name, name_span, seg_inline)) in segments.into_iter().enumerate() {
                self.known_namespaces.insert(hash_name(&name));
                if i > 0 {
                    qual_hash = hash_extend(qual_hash, b"::");
                }
                qual_hash = hash_extend(qual_hash, name.as_bytes());
                self.known_namespaces.insert(qual_hash);
                let mut modifiers = Vec::new();
                if specs.has(DeclSpecs::EXPORT) && i == 0 {
                    modifiers.push("export".to_owned());
                }
                if (specs.has(DeclSpecs::INLINE) && i == 0) || seg_inline {
                    modifiers.push("inline".to_owned());
                }
                let span =
                    ByteSpan::new(if i == 0 { decl_start } else { name_span.start }, open_end);
                let idx = self.push_entity(StructureEntity {
                    kind: EntityKind::Namespace,
                    name,
                    parent,
                    byte_span: span,
                    name_span,
                    line_span: self.line_idx.line_span(span),
                    modifiers,
                })?;
                parent = Some(idx);
                created.push(idx);
            }
            self.push_scope(Scope {
                kind: ScopeKind::Namespace,
                entity_idx: created.last().copied(),
                type_name: None,
                access: None,
                pending_typedef: None,
                anon_rollback: None,
                nested_ns_entities: created,
                decl_start,
                decl_specs: DeclSpecs::default(),
            })?;
        } else if self.peek().is_none() {
            return Err(FileOutcome::ParseError(
                "unterminated namespace declaration at end of file".to_owned(),
            ));
        }
        Ok(())
    }

    fn looks_like_cpp20_module(&self) -> bool {
        match self.peek_at(1).map(Token::kind) {
            Some(TokenKind::Semi | TokenKind::Colon) => true,
            Some(TokenKind::Ident) => match self.peek_at(2).map(Token::kind) {
                Some(TokenKind::Semi | TokenKind::Dot | TokenKind::Colon) => true,
                // Require `[[` for a C++20 module attribute so `module arr[4];` stays a variable (`#528` A3).
                Some(TokenKind::LBracket) => {
                    self.peek_at(3).is_some_and(|t| t.kind() == TokenKind::LBracket)
                }
                _ => false,
            },
            _ => false,
        }
    }

    fn looks_like_cpp20_import(&self) -> bool {
        match self.peek_at(1).map(Token::kind) {
            Some(TokenKind::LAngle | TokenKind::StringLit | TokenKind::Colon) => true,
            Some(TokenKind::Ident) => match self.peek_at(2).map(Token::kind) {
                Some(TokenKind::Semi | TokenKind::Dot | TokenKind::Colon) => true,
                Some(TokenKind::LBracket) => {
                    self.peek_at(3).is_some_and(|t| t.kind() == TokenKind::LBracket)
                }
                _ => false,
            },
            _ => false,
        }
    }

    fn read_module_name(&mut self, fallback_start: usize) -> (String, ByteSpan) {
        let name_start = self.peek().map_or(fallback_start, |t| t.span().start);
        let mut name = String::new();
        let mut name_end = name_start;
        while let Some(tok) = self.peek() {
            match tok.kind() {
                TokenKind::Ident => {
                    name.push_str(&self.text_of(tok));
                    name_end = tok.span().end;
                    self.pos += 1;
                }
                TokenKind::Dot => {
                    name.push('.');
                    name_end = tok.span().end;
                    self.pos += 1;
                }
                TokenKind::Colon => {
                    name.push(':');
                    name_end = tok.span().end;
                    self.pos += 1;
                }
                _ => break,
            }
        }
        (name, ByteSpan::new(name_start, name_end))
    }

    fn parse_cpp20_module(
        &mut self,
        decl_start: usize,
        specs: DeclSpecs,
    ) -> Result<(), FileOutcome> {
        self.pos += 1; // consume `module`
        if self.peek().is_some_and(|t| t.kind() == TokenKind::Semi) {
            self.pos += 1;
            return Ok(());
        }
        if self.peek().is_some_and(|t| t.kind() == TokenKind::Colon) {
            if self.skip_to_semi()?.is_none() && self.peek().is_none() {
                return Err(FileOutcome::ParseError(
                    "unterminated module fragment at end of file".to_owned(),
                ));
            }
            return Ok(());
        }
        let (name, name_span) = self.read_module_name(decl_start);
        self.skip_attributes()?;
        let Some(semi) = self.peek().filter(|t| t.kind() == TokenKind::Semi) else {
            return Err(FileOutcome::ParseError(
                "unterminated module declaration at end of file".to_owned(),
            ));
        };
        let end_byte = semi.span().end;
        self.pos += 1;
        if !name.is_empty() {
            let mut modifiers = Vec::new();
            if specs.has(DeclSpecs::EXPORT) {
                modifiers.push("export".to_owned());
            }
            modifiers.push("module".to_owned());
            let span = ByteSpan::new(decl_start, end_byte);
            self.push_entity(StructureEntity {
                kind: EntityKind::Namespace,
                name,
                parent: None,
                byte_span: span,
                name_span,
                line_span: self.line_idx.line_span(span),
                modifiers,
            })?;
        }
        Ok(())
    }

    fn parse_cpp20_import(&mut self, decl_start: usize) -> Result<(), FileOutcome> {
        self.pos += 1; // consume `import`
        let Some(tok) = self.peek() else {
            return Ok(());
        };
        let target = match tok.kind() {
            TokenKind::LAngle => {
                // Reconstruct angled header-unit name from unspliced tokens so inline comments
                // and line splices never leak into the target string (`#528` B13 #1).
                let mut s = String::from("<");
                self.pos += 1;
                while let Some(t) = self.peek() {
                    self.pos += 1;
                    if t.kind() == TokenKind::RAngle {
                        s.push('>');
                        break;
                    }
                    if t.kind() == TokenKind::Semi {
                        return Ok(());
                    }
                    if !t.kind().is_preproc() {
                        s.push_str(&self.text_of(t));
                    }
                }
                s
            }
            TokenKind::StringLit => {
                let raw = self.text_of(tok);
                let inner = raw.trim_matches('"').to_owned();
                self.pos += 1;
                inner
            }
            TokenKind::Colon | TokenKind::Ident => self.read_module_name(decl_start).0,
            _ => return Ok(()),
        };
        let Some(end_byte) = self.skip_to_semi()? else {
            return Err(FileOutcome::ParseError(
                "unterminated import declaration at end of file".to_owned(),
            ));
        };
        if !target.is_empty() {
            self.push_relation(StructureRelation {
                kind: RelationKind::Imports,
                source: None,
                target,
                byte_span: ByteSpan::new(decl_start, end_byte),
            })?;
        }
        Ok(())
    }

    fn parse_concept(&mut self, decl_start: usize, specs: DeclSpecs) -> Result<(), FileOutcome> {
        self.pos += 1; // consume `concept`
        let Some(name_tok) = self.peek().filter(|t| t.kind() == TokenKind::Ident) else {
            if self.skip_to_semi()?.is_none() && self.peek().is_none() {
                return Err(FileOutcome::ParseError(
                    "unterminated concept declaration at end of file".to_owned(),
                ));
            }
            return Ok(());
        };
        let name = self.text_of(name_tok).into_owned();
        let name_span = name_tok.span();
        self.pos += 1;
        let Some(end_byte) = self.skip_to_semi()? else {
            return Err(FileOutcome::ParseError(
                "unterminated concept declaration at end of file".to_owned(),
            ));
        };
        let mut modifiers = vec!["concept".to_owned()];
        if specs.has(DeclSpecs::TEMPLATE) {
            modifiers.push("template".to_owned());
        }
        if specs.has(DeclSpecs::EXPORT) {
            modifiers.push("export".to_owned());
        }
        let span = ByteSpan::new(decl_start, end_byte);
        let parent = self.current_parent();
        self.push_entity(StructureEntity {
            kind: EntityKind::Trait,
            name,
            parent,
            byte_span: span,
            name_span,
            line_span: self.line_idx.line_span(span),
            modifiers,
        })?;
        Ok(())
    }

    fn parse_using(&mut self, decl_start: usize, specs: DeclSpecs) -> Result<(), FileOutcome> {
        self.pos += 1; // consume `using`
        if self.peek().is_some_and(|t| self.is_ident(t, "namespace")) {
            if self.skip_to_semi()?.is_none() && self.peek().is_none() {
                return Err(FileOutcome::ParseError(
                    "unterminated using directive at end of file".to_owned(),
                ));
            }
            return Ok(());
        }
        let Some(name_tok) = self.peek().filter(|t| t.kind() == TokenKind::Ident) else {
            if self.skip_to_semi()?.is_none() && self.peek().is_none() {
                return Err(FileOutcome::ParseError(
                    "unterminated using declaration at end of file".to_owned(),
                ));
            }
            return Ok(());
        };
        let save = self.pos;
        let name = self.text_of(name_tok).into_owned();
        let name_span = name_tok.span();
        self.pos += 1;
        self.skip_attributes()?;
        if self.peek().is_some_and(|t| t.kind() == TokenKind::Eq) {
            let Some(end_byte) = self.skip_to_semi()? else {
                return Err(FileOutcome::ParseError(
                    "unterminated using alias at end of file".to_owned(),
                ));
            };
            let mut modifiers = vec!["using".to_owned()];
            if specs.has(DeclSpecs::TEMPLATE) {
                modifiers.push("template".to_owned());
            }
            if specs.has(DeclSpecs::EXPORT) {
                modifiers.push("export".to_owned());
            }
            if let Some(acc) = self.enclosing_record_access() {
                modifiers.push(acc.to_owned());
            }
            let span = ByteSpan::new(decl_start, end_byte);
            let parent = self.current_parent();
            self.push_entity(StructureEntity {
                kind: EntityKind::TypeAlias,
                name,
                parent,
                byte_span: span,
                name_span,
                line_span: self.line_idx.line_span(span),
                modifiers,
            })?;
            return Ok(());
        }
        self.pos = save;
        if self.skip_to_semi()?.is_none() && self.peek().is_none() {
            return Err(FileOutcome::ParseError(
                "unterminated using declaration at end of file".to_owned(),
            ));
        }
        Ok(())
    }

    fn try_parse_record_definition(
        &mut self,
        decl_start: usize,
        specs: DeclSpecs,
    ) -> Result<bool, FileOutcome> {
        let save = self.pos;
        let Some(kw_tok) = self.peek() else {
            return Ok(false);
        };
        let (entity_kind, scope_kind, default_access) = match self.text_of(kw_tok).as_ref() {
            "class" => (EntityKind::Class, ScopeKind::Class, "private"),
            "struct" => (EntityKind::Struct, ScopeKind::Struct, "public"),
            "union" => (EntityKind::Union, ScopeKind::Union, "public"),
            _ => return Ok(false),
        };
        self.pos += 1;
        self.skip_attributes()?;

        // Zero-allocation fast reject for common elaborated pointer/reference specifiers
        // (`struct Node *next;`, `union U &u;`, `#528` C8 #2).
        if let Some(first_tok) = self.peek()
            && first_tok.kind() == TokenKind::Ident
            && let Some(second_tok) = self.peek_at(1)
            && !matches!(
                second_tok.kind(),
                TokenKind::Ident
                    | TokenKind::LParen
                    | TokenKind::LAngle
                    | TokenKind::ColonColon
                    | TokenKind::Colon
                    | TokenKind::LBrace
                    | TokenKind::Semi
                    | TokenKind::LBracket
            )
        {
            self.pos = save;
            return Ok(false);
        }

        let mut is_final = false;
        let mut look_name_tokens: Vec<(String, ByteSpan)> = Vec::new();
        while let Some(tok) = self.peek() {
            if tok.kind() != TokenKind::Ident {
                break;
            }
            let text = self.text_of(tok);
            // `final` is C++-only (`#528` A5).
            if self.is_cpp() && text.as_ref() == "final" && !look_name_tokens.is_empty() {
                is_final = true;
                self.pos += 1;
                break;
            }
            // Function-like export/visibility macro BEFORE the tag name
            // (`class FMT_SO_VISIBILITY("default") format_error : ...`).
            if look_name_tokens.is_empty()
                && is_macro_like_ident(text.as_ref())
                && self.peek_at(1).is_some_and(|t| t.kind() == TokenKind::LParen)
            {
                self.pos += 1;
                self.skip_balanced(TokenKind::LParen, TokenKind::RParen)?;
                self.skip_attributes()?;
                continue;
            }
            let mut full_name = text.into_owned();
            let start_span = tok.span().start;
            let mut end_span = tok.span().end;
            self.pos += 1;
            loop {
                if self.peek().is_some_and(|t| t.kind() == TokenKind::LAngle) {
                    let ang_tok_start = self.pos;
                    if let Some(ang_end) = self.skip_angle_brackets()? {
                        // Reconstruct template specialization from unspliced tokens (`#528` B13 #1).
                        let spec_text = self.format_token_range(ang_tok_start, self.pos);
                        full_name.push_str(&spec_text);
                        end_span = ang_end;
                    } else {
                        break;
                    }
                }
                if self.peek().is_some_and(|t| t.kind() == TokenKind::ColonColon) {
                    self.pos += 1;
                    if let Some(seg) = self.peek().filter(|t| t.kind() == TokenKind::Ident) {
                        full_name.push_str("::");
                        full_name.push_str(&self.text_of(seg));
                        end_span = seg.span().end;
                        self.pos += 1;
                        continue;
                    }
                }
                break;
            }
            look_name_tokens.push((full_name, ByteSpan::new(start_span, end_span)));
            self.skip_attributes()?;
            if look_name_tokens.last().is_some_and(|(n, _)| n.contains('<'))
                || look_name_tokens.len() >= 4
            {
                break;
            }
        }
        if self.is_cpp() && !is_final && self.peek().is_some_and(|t| self.is_ident(t, "final")) {
            is_final = true;
            self.pos += 1;
        }

        let next_kind = self.peek().map(Token::kind);
        // `final` is never legal on a forward declaration (`struct Node final;` is a variable/field, `#528` A5).
        if is_final && next_kind == Some(TokenKind::Semi) {
            self.pos = save;
            return Ok(false);
        }

        if look_name_tokens.len() >= 2 {
            let first_name = &look_name_tokens[0].0;
            let prefix_all_export_macros = !self.known_records.contains(&hash_name(first_name))
                && look_name_tokens[..look_name_tokens.len() - 1]
                    .iter()
                    .all(|(n, _)| !n.contains("::") && !n.contains('<') && is_macro_like_ident(n));
            if !prefix_all_export_macros {
                self.pos = save;
                return Ok(false);
            }
            if next_kind == Some(TokenKind::Semi)
                && (self.in_record()
                    || specs.has(DeclSpecs::EXTERN)
                    || specs.has(DeclSpecs::STATIC)
                    || specs.has_const_qualifier())
            {
                self.pos = save;
                return Ok(false);
            }
            // Reject `struct MY_TYPE var{1};` value brace-initializers (`#528` B11 #1).
            if next_kind == Some(TokenKind::LBrace) && self.brace_looks_like_value_init(self.pos) {
                self.pos = save;
                return Ok(false);
            }
        }
        let tag_name = look_name_tokens.pop();

        if next_kind == Some(TokenKind::Semi) && !specs.has(DeclSpecs::TYPEDEF) {
            self.pos += 1;
            return Ok(true);
        }
        if !matches!(next_kind, Some(TokenKind::Colon | TokenKind::LBrace)) {
            self.pos = save;
            return Ok(false);
        }

        let base_start = if next_kind == Some(TokenKind::Colon) {
            self.pos += 1;
            let b_start = self.pos;
            let mut tracker = DepthTracker::default();
            while let Some(t) = self.peek() {
                match t.kind() {
                    TokenKind::LBrace if tracker.at_top() => break,
                    TokenKind::Semi => {
                        self.pos = save;
                        return Ok(false);
                    }
                    TokenKind::RBrace if tracker.delim == 0 => {
                        self.pos = save;
                        return Ok(false);
                    }
                    TokenKind::LAngle | TokenKind::RAngle | TokenKind::RShift
                        if tracker.delim == 0 =>
                    {
                        tracker.step_angle(t.kind())?;
                        self.pos += 1;
                    }
                    TokenKind::LParen
                    | TokenKind::LBracket
                    | TokenKind::RParen
                    | TokenKind::RBracket => {
                        tracker.step_delim(t.kind(), self.scopes.len())?;
                        self.pos += 1;
                    }
                    _ => self.pos += 1,
                }
            }
            Some((b_start, self.pos))
        } else {
            None
        };

        let Some(open_brace) = self.peek().filter(|t| t.kind() == TokenKind::LBrace) else {
            self.pos = save;
            return Ok(false);
        };
        let open_brace_idx = self.pos;
        self.pos += 1;

        let parent = self.current_parent();
        let mut modifiers = Vec::new();
        if specs.has(DeclSpecs::TEMPLATE) {
            modifiers.push("template".to_owned());
        }
        if specs.has(DeclSpecs::EXPORT) {
            modifiers.push("export".to_owned());
        }
        if is_final {
            modifiers.push("final".to_owned());
        }
        if specs.has(DeclSpecs::TYPEDEF) {
            modifiers.push("typedef".to_owned());
        }
        if let Some(acc) = self.enclosing_record_access() {
            modifiers.push(acc.to_owned());
        }

        let scope_access = self.is_cpp().then_some(default_access);
        let relations_len_before = self.relations.len();

        let (entity_idx, type_name, pending_typedef) = if let Some((name, name_span)) = tag_name {
            let before_tpl = name.split('<').next().unwrap_or(&name);
            let short_name = before_tpl.rsplit("::").next().unwrap_or(before_tpl).to_owned();
            self.known_records.insert(hash_name(&short_name));
            self.known_records.insert(hash_name(before_tpl));
            let span = ByteSpan::new(decl_start, open_brace.span().end);
            let idx = self.push_entity(StructureEntity {
                kind: entity_kind,
                name,
                parent,
                byte_span: span,
                name_span,
                line_span: self.line_idx.line_span(span),
                modifiers,
            })?;
            let pt = specs.has(DeclSpecs::TYPEDEF).then_some(PendingTypedef {
                start_byte: decl_start,
                anon_entity_idx: None,
                relations_len_before,
            });
            (Some(idx), Some(short_name), pt)
        } else if specs.has(DeclSpecs::TYPEDEF) {
            let span = ByteSpan::new(decl_start, open_brace.span().end);
            let idx = self.push_entity(StructureEntity {
                kind: entity_kind,
                name: String::new(),
                parent,
                byte_span: span,
                name_span: open_brace.span(),
                line_span: self.line_idx.line_span(span),
                modifiers,
            })?;
            (
                Some(idx),
                None,
                Some(PendingTypedef {
                    start_byte: decl_start,
                    anon_entity_idx: Some(idx),
                    relations_len_before,
                }),
            )
        } else {
            // Anonymous non-typedef `struct { ... }` / `union { ... }`:
            // - Outside a record (`#528` B2 #1): skip body (preserving `#include`/`#define`) and
            //   parse trailing variable/const declarator so no orphan `Field` leaks!
            // - Inside a record (`#528` B2 #2 & C7a): push a zero-lookahead rollback `Transparent`
            //   scope that keeps promoted fields on `;`/`}` (after skipping trailing attributes)
            //   or rolls them back in O(N) when a named field follows!
            if !self.in_record() {
                self.pos = open_brace_idx;
                let _ = self.skip_function_body()?;
                let _ = self.consume_post_record_tail(decl_start, specs)?;
                return Ok(true);
            }
            self.push_scope(Scope {
                kind: ScopeKind::Transparent,
                entity_idx: None,
                type_name: None,
                access: scope_access,
                pending_typedef: None,
                anon_rollback: Some(AnonRollback {
                    entities_len_before: self.entities.len(),
                    relations_len_before,
                }),
                nested_ns_entities: Vec::new(),
                decl_start,
                decl_specs: specs,
            })?;
            return Ok(true);
        };

        if let (Some(idx), Some((b_start, b_end))) = (entity_idx, base_start) {
            self.emit_base_relations(idx, b_start, b_end)?;
        }

        self.push_scope(Scope {
            kind: scope_kind,
            entity_idx,
            type_name,
            access: scope_access,
            pending_typedef,
            anon_rollback: None,
            nested_ns_entities: Vec::new(),
            decl_start,
            decl_specs: specs,
        })?;
        Ok(true)
    }

    fn brace_looks_like_value_init(&self, open_brace_pos: usize) -> bool {
        self.tokens.get(open_brace_pos + 1).is_some_and(|t| {
            matches!(
                t.kind(),
                TokenKind::Number
                    | TokenKind::StringLit
                    | TokenKind::CharLit
                    | TokenKind::Bang
                    | TokenKind::Tilde
                    | TokenKind::Amp
                    | TokenKind::Star
                    | TokenKind::Op
            )
        })
    }

    fn emit_base_relations(
        &mut self,
        owner_idx: usize,
        start: usize,
        end: usize,
    ) -> Result<(), FileOutcome> {
        let mut i = start;
        while i < end {
            let mut tracker = DepthTracker::default();
            let item_start = i;
            while i < end {
                let kind = self.tokens[i].kind();
                if kind == TokenKind::Comma && tracker.at_top() {
                    break;
                }
                match kind {
                    TokenKind::LAngle | TokenKind::RAngle | TokenKind::RShift
                        if tracker.delim == 0 =>
                    {
                        let _ = tracker.step_angle(kind);
                    }
                    TokenKind::LParen
                    | TokenKind::LBracket
                    | TokenKind::RParen
                    | TokenKind::RBracket => {
                        let _ = tracker.step_delim(kind, 0);
                    }
                    _ => {}
                }
                i += 1;
            }
            let item_end = i;
            if i < end && self.tokens[i].kind() == TokenKind::Comma {
                i += 1;
            }
            let mut s = item_start;
            while s < item_end {
                let t = self.tokens[s];
                if t.kind() == TokenKind::Ident
                    && matches!(
                        self.text_of(t).as_ref(),
                        "public" | "protected" | "private" | "virtual"
                    )
                {
                    s += 1;
                } else {
                    break;
                }
            }
            let mut e = item_end;
            while e > s && self.tokens[e - 1].kind() == TokenKind::Ellipsis {
                e -= 1;
            }
            if s < e {
                let span =
                    ByteSpan::new(self.tokens[s].span().start, self.tokens[e - 1].span().end);
                // Reconstruct base-class target from unspliced tokens (`#528` B13 #1).
                let target = self.format_token_range(s, e);
                if !target.is_empty() {
                    self.push_relation(StructureRelation {
                        kind: RelationKind::Inherits,
                        source: Some(owner_idx),
                        target,
                        byte_span: span,
                    })?;
                }
            }
        }
        Ok(())
    }

    fn try_parse_enum_definition(
        &mut self,
        decl_start: usize,
        specs: DeclSpecs,
    ) -> Result<bool, FileOutcome> {
        let save = self.pos;
        self.pos += 1; // consume `enum`
        let mut is_scoped = false;
        // `enum class` / `enum struct` is C++-only (`#528` A5).
        if self.is_cpp()
            && self.peek().is_some_and(|t| self.is_ident(t, "class") || self.is_ident(t, "struct"))
        {
            is_scoped = true;
            self.pos += 1;
        }
        self.skip_attributes()?;

        // Skip leading export/visibility macros on `enum` definitions (`enum API_EXPORT Status {`,
        // `enum FMT_SO_VISIBILITY("default") Color {`, `#528` B11 #2).
        while let Some(tok) = self.peek().filter(|t| t.kind() == TokenKind::Ident) {
            let word = self.text_of(tok);
            if is_macro_like_ident(word.as_ref()) {
                if self.peek_at(1).is_some_and(|t| t.kind() == TokenKind::LParen) {
                    self.pos += 1;
                    self.skip_balanced(TokenKind::LParen, TokenKind::RParen)?;
                    self.skip_attributes()?;
                    continue;
                }
                if self.peek_at(1).is_some_and(|t| t.kind() == TokenKind::Ident)
                    && self.peek_at(2).is_some_and(|t| {
                        matches!(
                            t.kind(),
                            TokenKind::LBrace
                                | TokenKind::Colon
                                | TokenKind::Semi
                                | TokenKind::ColonColon
                        )
                    })
                {
                    self.pos += 1;
                    self.skip_attributes()?;
                    continue;
                }
            }
            break;
        }

        let tag_name = if let Some(tok) = self.peek().filter(|t| t.kind() == TokenKind::Ident) {
            let mut full = self.text_of(tok).into_owned();
            let start = tok.span().start;
            let mut end = tok.span().end;
            self.pos += 1;
            while self.peek().is_some_and(|t| t.kind() == TokenKind::ColonColon) {
                self.pos += 1;
                if let Some(seg) = self.peek().filter(|t| t.kind() == TokenKind::Ident) {
                    full.push_str("::");
                    full.push_str(&self.text_of(seg));
                    end = seg.span().end;
                    self.pos += 1;
                } else {
                    break;
                }
            }
            Some((full, ByteSpan::new(start, end)))
        } else {
            None
        };

        if self.peek().is_some_and(|t| t.kind() == TokenKind::Colon) {
            self.pos += 1;
            while let Some(t) = self.peek() {
                if matches!(t.kind(), TokenKind::LBrace | TokenKind::Semi | TokenKind::RBrace) {
                    break;
                }
                self.pos += 1;
            }
        }

        if self.peek().is_some_and(|t| t.kind() == TokenKind::Semi)
            && !specs.has(DeclSpecs::TYPEDEF)
        {
            self.pos += 1;
            return Ok(true);
        }
        let Some(open_brace) = self.peek().filter(|t| t.kind() == TokenKind::LBrace) else {
            self.pos = save;
            return Ok(false);
        };
        self.pos += 1;

        let parent = self.current_parent();
        let mut modifiers = Vec::new();
        if is_scoped {
            modifiers.push("scoped".to_owned());
        }
        if specs.has(DeclSpecs::EXPORT) {
            modifiers.push("export".to_owned());
        }
        if specs.has(DeclSpecs::TYPEDEF) {
            modifiers.push("typedef".to_owned());
        }
        if let Some(acc) = self.enclosing_record_access() {
            modifiers.push(acc.to_owned());
        }

        let relations_len_before = self.relations.len();
        let (entity_idx, pending_typedef) = if let Some((name, name_span)) = tag_name {
            let span = ByteSpan::new(decl_start, open_brace.span().end);
            let idx = self.push_entity(StructureEntity {
                kind: EntityKind::Enum,
                name,
                parent,
                byte_span: span,
                name_span,
                line_span: self.line_idx.line_span(span),
                modifiers,
            })?;
            let pt = specs.has(DeclSpecs::TYPEDEF).then_some(PendingTypedef {
                start_byte: decl_start,
                anon_entity_idx: None,
                relations_len_before,
            });
            (Some(idx), pt)
        } else if specs.has(DeclSpecs::TYPEDEF) {
            let span = ByteSpan::new(decl_start, open_brace.span().end);
            let idx = self.push_entity(StructureEntity {
                kind: EntityKind::Enum,
                name: String::new(),
                parent,
                byte_span: span,
                name_span: open_brace.span(),
                line_span: self.line_idx.line_span(span),
                modifiers,
            })?;
            (
                Some(idx),
                Some(PendingTypedef {
                    start_byte: decl_start,
                    anon_entity_idx: Some(idx),
                    relations_len_before,
                }),
            )
        } else {
            (None, None)
        };

        self.push_scope(Scope {
            kind: ScopeKind::Enum,
            entity_idx,
            type_name: None,
            access: None,
            pending_typedef,
            anon_rollback: None,
            nested_ns_entities: Vec::new(),
            decl_start,
            decl_specs: specs,
        })?;
        Ok(true)
    }

    /// Reconstruct a clean type/template/base-class string from unspliced tokens (stripping
    /// inline comments and backslash continuations automatically, `#528` B13 #1).
    fn format_token_range(&self, start: usize, end: usize) -> String {
        let mut out = String::new();
        let mut prev_kind: Option<TokenKind> = None;
        let mut paren_depth = 0usize;
        for &tok in &self.tokens[start..end] {
            let kind = tok.kind();
            if kind.is_preproc() {
                continue;
            }
            if let Some(prev) = prev_kind {
                let no_space_after = matches!(
                    prev,
                    TokenKind::ColonColon
                        | TokenKind::LParen
                        | TokenKind::LBracket
                        | TokenKind::Tilde
                        | TokenKind::Bang
                ) || (prev == TokenKind::LAngle && paren_depth == 0);
                let no_space_before = matches!(
                    kind,
                    TokenKind::ColonColon
                        | TokenKind::Comma
                        | TokenKind::RParen
                        | TokenKind::RBracket
                        | TokenKind::Ellipsis
                ) || (matches!(kind, TokenKind::RAngle | TokenKind::RShift)
                    && paren_depth == 0)
                    || (kind == TokenKind::LAngle
                        && paren_depth == 0
                        && matches!(
                            prev,
                            TokenKind::Ident | TokenKind::RAngle | TokenKind::RShift
                        ))
                    || (kind == TokenKind::LParen
                        && matches!(
                            prev,
                            TokenKind::Ident | TokenKind::RParen | TokenKind::RBracket
                        ));
                if !no_space_after && !no_space_before {
                    out.push(' ');
                }
            }
            out.push_str(&self.text_of(tok));
            match kind {
                TokenKind::LParen | TokenKind::LBracket => paren_depth += 1,
                TokenKind::RParen | TokenKind::RBracket => {
                    paren_depth = paren_depth.saturating_sub(1);
                }
                _ => {}
            }
            prev_kind = Some(kind);
        }
        out
    }

    fn skip_member_init_list(&mut self) -> Result<(), FileOutcome> {
        if self.peek().is_some_and(|t| t.kind() == TokenKind::Colon) {
            self.pos += 1;
        }
        loop {
            let _ = self.drain_preproc()?;
            let mut saw_name = false;
            while let Some(tok) = self.peek() {
                match tok.kind() {
                    TokenKind::Ident => {
                        saw_name = true;
                        let is_decltype = self.text_of(tok).as_ref() == "decltype";
                        self.pos += 1;
                        if is_decltype && self.peek().is_some_and(|t| t.kind() == TokenKind::LParen)
                        {
                            self.skip_balanced(TokenKind::LParen, TokenKind::RParen)?;
                        }
                    }
                    TokenKind::ColonColon => {
                        saw_name = true;
                        self.pos += 1;
                    }
                    TokenKind::LAngle => {
                        self.skip_angle_brackets()?;
                    }
                    TokenKind::LParen | TokenKind::LBrace | TokenKind::Semi | TokenKind::RBrace => {
                        break;
                    }
                    k if k.is_preproc() => {
                        self.try_handle_preproc(tok)?;
                    }
                    _ => self.pos += 1,
                }
            }
            if !saw_name {
                return Ok(());
            }
            match self.peek().map(Token::kind) {
                Some(TokenKind::LParen) => {
                    self.skip_balanced(TokenKind::LParen, TokenKind::RParen)?;
                }
                Some(TokenKind::LBrace) => {
                    self.skip_balanced(TokenKind::LBrace, TokenKind::RBrace)?;
                }
                _ => return Ok(()),
            }
            if self.peek().is_some_and(|t| t.kind() == TokenKind::Ellipsis) {
                self.pos += 1;
            }
            // Drain `#ifdef`/`#else`/`#endif` after each initializer before checking `,` (`#528` A1).
            let saw_branch_switch = self.drain_preproc()?;
            if self.peek().is_some_and(|t| t.kind() == TokenKind::Comma) {
                self.pos += 1;
                continue;
            }
            if saw_branch_switch
                && self
                    .peek()
                    .is_some_and(|t| matches!(t.kind(), TokenKind::Ident | TokenKind::ColonColon))
            {
                continue;
            }
            return Ok(());
        }
    }

    /// Skip a `{ ... }` function/method body with preprocessor branch-depth reconciliation,
    /// `__cplusplus` guard skipping (`#528` B10 #1), split-close transfer (`#528` B1 #2),
    /// uniform `MAX_NESTING_DEPTH`, and fail-closed EOF / unclosed inner delimiter checks (`#528` D3).
    fn skip_function_body(&mut self) -> Result<usize, FileOutcome> {
        let Some(_open) = self.peek().filter(|t| t.kind() == TokenKind::LBrace) else {
            return Ok(self.peek().map_or(0, |t| t.span().start));
        };
        self.pos += 1;
        let mut depth = 1usize;
        let mut pb_depth = 0usize;
        let mut body_pp: Vec<BodyPpFrame> = Vec::new();

        while let Some(tok) = self.peek() {
            match tok.kind() {
                TokenKind::PreprocIf { cpp_guard } => {
                    if body_pp.len() >= MAX_NESTING_DEPTH {
                        return Err(nesting_cap_err());
                    }
                    let skipped = self.should_skip_guard(cpp_guard);
                    body_pp.push(BodyPpFrame {
                        depth_at_if: depth,
                        pb_depth_at_if: pb_depth,
                        first_branch_depth: None,
                        first_branch_pb_depth: None,
                        cpp_guard,
                        arm_was_skipped: skipped,
                    });
                    self.pos += 1;
                    if skipped {
                        self.skip_preproc_arm_to_sibling_or_endif();
                    }
                }
                TokenKind::PreprocElif { cpp_guard } => {
                    self.pos += 1;
                    let mut skip_arm = false;
                    if let Some(frame) = body_pp.last_mut() {
                        if !frame.arm_was_skipped && frame.first_branch_depth.is_none() {
                            frame.first_branch_depth = Some(depth);
                            frame.first_branch_pb_depth = Some(pb_depth);
                        }
                        depth = frame.depth_at_if;
                        pb_depth = frame.pb_depth_at_if;
                        frame.cpp_guard = cpp_guard;
                        skip_arm = self.should_skip_guard(cpp_guard);
                        frame.arm_was_skipped = skip_arm;
                    } else if !self.pp_branches.is_empty() {
                        self.skip_preproc_branch_to_endif();
                        self.pp_branches.pop();
                    }
                    if skip_arm {
                        self.skip_preproc_arm_to_sibling_or_endif();
                    }
                }
                TokenKind::PreprocElse => {
                    self.pos += 1;
                    let mut skip_arm = false;
                    if let Some(frame) = body_pp.last_mut() {
                        if !frame.arm_was_skipped && frame.first_branch_depth.is_none() {
                            frame.first_branch_depth = Some(depth);
                            frame.first_branch_pb_depth = Some(pb_depth);
                        }
                        depth = frame.depth_at_if;
                        pb_depth = frame.pb_depth_at_if;
                        let next_guard = Self::else_guard(frame.cpp_guard);
                        frame.cpp_guard = next_guard;
                        skip_arm = self.should_skip_guard(next_guard);
                        frame.arm_was_skipped = skip_arm;
                    } else if !self.pp_branches.is_empty() {
                        self.skip_preproc_branch_to_endif();
                        self.pp_branches.pop();
                    }
                    if skip_arm {
                        self.skip_preproc_arm_to_sibling_or_endif();
                    }
                }
                TokenKind::PreprocEndif => {
                    if let Some(frame) = body_pp.pop() {
                        if let Some(d) = frame.first_branch_depth {
                            depth = if frame.arm_was_skipped { d } else { depth.max(d) };
                        }
                        if let Some(p) = frame.first_branch_pb_depth {
                            pb_depth = if frame.arm_was_skipped { p } else { pb_depth.max(p) };
                        }
                    } else {
                        self.pp_branches.pop();
                    }
                    self.pos += 1;
                }
                TokenKind::PreprocInclude(_)
                | TokenKind::PreprocDefineObj(_)
                | TokenKind::PreprocDefineFn(_)
                | TokenKind::PreprocError => {
                    self.try_handle_preproc(tok)?;
                }
                TokenKind::LBrace => {
                    depth += 1;
                    if self.scopes.len().saturating_add(depth).saturating_add(pb_depth)
                        > MAX_NESTING_DEPTH
                    {
                        return Err(nesting_cap_err());
                    }
                    self.pos += 1;
                }
                TokenKind::RBrace => {
                    depth -= 1;
                    self.pos += 1;
                    if depth == 0 {
                        if pb_depth > 0 {
                            return Err(FileOutcome::ParseError(
                                "unterminated delimiter before closing brace".to_owned(),
                            ));
                        }
                        // Transfer any open `#ifdef` frames onto `self.pp_branches` with
                        // `depth_at_if = self.scopes.len() + 1` so a following `#else` arm
                        // closing the same function is skipped cleanly (`#528` B1 #2).
                        let transferred_depth = self.scopes.len() + 1;
                        for frame in body_pp {
                            self.push_pp_branch(PreprocBranch {
                                depth_at_if: transferred_depth,
                                cpp_guard: frame.cpp_guard,
                            })?;
                        }
                        return Ok(tok.span().end);
                    }
                }
                TokenKind::LParen | TokenKind::LBracket => {
                    pb_depth += 1;
                    if self.scopes.len().saturating_add(depth).saturating_add(pb_depth)
                        > MAX_NESTING_DEPTH
                    {
                        return Err(nesting_cap_err());
                    }
                    self.pos += 1;
                }
                TokenKind::RParen | TokenKind::RBracket => {
                    pb_depth = pb_depth.saturating_sub(1);
                    self.pos += 1;
                }
                _ => self.pos += 1,
            }
        }
        Err(FileOutcome::ParseError("unterminated block body at end of file".to_owned()))
    }

    fn skip_attributes(&mut self) -> Result<(), FileOutcome> {
        loop {
            let Some(tok) = self.peek() else {
                return Ok(());
            };
            if tok.kind() == TokenKind::LBracket
                && self.peek_at(1).is_some_and(|t| t.kind() == TokenKind::LBracket)
            {
                self.skip_balanced(TokenKind::LBracket, TokenKind::RBracket)?;
                continue;
            }
            if tok.kind() == TokenKind::Ident {
                match self.text_of(tok).as_ref() {
                    "__attribute__" | "__attribute" | "__declspec" | "alignas" | "_Alignas"
                    | "__pragma" | "_Pragma" => {
                        self.pos += 1;
                        if self.peek().is_some_and(|t| t.kind() == TokenKind::LParen) {
                            self.skip_balanced(TokenKind::LParen, TokenKind::RParen)?;
                        }
                        continue;
                    }
                    "__extension__" | "__restrict" | "__restrict__" | "restrict" => {
                        self.pos += 1;
                        continue;
                    }
                    _ => {}
                }
            }
            return Ok(());
        }
    }

    fn skip_requires_clause(&mut self) -> Result<(), FileOutcome> {
        if !self.peek().is_some_and(|t| self.is_ident(t, "requires")) {
            return Ok(());
        }
        self.pos += 1;
        loop {
            let Some(tok) = self.peek() else {
                return Ok(());
            };
            match tok.kind() {
                TokenKind::LParen => {
                    self.skip_balanced(TokenKind::LParen, TokenKind::RParen)?;
                }
                TokenKind::Ident if self.text_of(tok).as_ref() == "requires" => {
                    self.pos += 1;
                    if self.peek().is_some_and(|t| t.kind() == TokenKind::LParen) {
                        self.skip_balanced(TokenKind::LParen, TokenKind::RParen)?;
                    }
                    if self.peek().is_some_and(|t| t.kind() == TokenKind::LBrace) {
                        self.skip_balanced(TokenKind::LBrace, TokenKind::RBrace)?;
                    }
                }
                TokenKind::Bang | TokenKind::ColonColon | TokenKind::Ident => {
                    if tok.kind() == TokenKind::Bang {
                        self.pos += 1;
                    }
                    if self.peek().is_some_and(|t| t.kind() == TokenKind::LParen) {
                        self.skip_balanced(TokenKind::LParen, TokenKind::RParen)?;
                    } else {
                        if self.peek().is_some_and(|t| t.kind() == TokenKind::ColonColon) {
                            self.pos += 1;
                        }
                        if self.peek().is_some_and(|t| t.kind() == TokenKind::Ident) {
                            self.pos += 1;
                            if self.peek().is_some_and(|t| t.kind() == TokenKind::LAngle) {
                                self.skip_angle_brackets()?;
                            }
                            while self.peek().is_some_and(|t| t.kind() == TokenKind::ColonColon) {
                                self.pos += 1;
                                if self.peek().is_some_and(|t| self.is_ident(t, "template")) {
                                    self.pos += 1;
                                }
                                if self.peek().is_some_and(|t| t.kind() == TokenKind::Ident) {
                                    self.pos += 1;
                                    if self.peek().is_some_and(|t| t.kind() == TokenKind::LAngle) {
                                        self.skip_angle_brackets()?;
                                    }
                                } else {
                                    break;
                                }
                            }
                        }
                    }
                }
                _ => return Ok(()),
            }

            if let Some(next) = self.peek()
                && (next.kind() == TokenKind::AmpAmp
                    || (next.kind() == TokenKind::Op && self.text_of(next).as_ref() == "||"))
            {
                self.pos += 1;
                continue;
            }
            return Ok(());
        }
    }

    fn skip_balanced(
        &mut self,
        open: TokenKind,
        close: TokenKind,
    ) -> Result<Option<usize>, FileOutcome> {
        let _ = close;
        self.skip_balanced_inner(open, None).map(|opt| opt.map(|(_, after)| after))
    }

    fn collect_balanced_into(
        &mut self,
        open: TokenKind,
        close: TokenKind,
        out: &mut Vec<usize>,
    ) -> Result<Option<(usize, usize)>, FileOutcome> {
        let _ = close;
        self.skip_balanced_inner(open, Some(out))
    }

    /// Skip (and optionally collect active token indices for) a balanced delimiter group while
    /// enforcing heterogeneous delimiter matching (`(`, `[`, `{`), `MAX_NESTING_DEPTH`,
    /// preprocessor guard skipping, and fail-closed EOF (`#528` D3 #1).
    fn skip_balanced_inner(
        &mut self,
        open: TokenKind,
        mut out: Option<&mut Vec<usize>>,
    ) -> Result<Option<(usize, usize)>, FileOutcome> {
        if !self.peek().is_some_and(|t| t.kind() == open) {
            return Ok(None);
        }
        let start_out = out.as_ref().map_or(self.pos, |v| v.len());
        let mut stack: Vec<TokenKind> = Vec::new();
        let mut local_pp: Vec<(usize, CppGuardKind)> = Vec::new();

        while let Some(tok) = self.peek() {
            let kind = tok.kind();
            if kind.is_preproc_item() || kind == TokenKind::PreprocError {
                self.try_handle_preproc(tok)?;
                continue;
            }
            if kind.is_preproc_cond() {
                match kind {
                    TokenKind::PreprocIf { cpp_guard } => {
                        if local_pp.len() >= MAX_NESTING_DEPTH {
                            return Err(nesting_cap_err());
                        }
                        local_pp.push((stack.len(), cpp_guard));
                        self.pos += 1;
                        if self.should_skip_guard(cpp_guard) {
                            self.skip_preproc_arm_to_sibling_or_endif();
                        }
                    }
                    TokenKind::PreprocElif { cpp_guard } => {
                        self.pos += 1;
                        if let Some((depth_at_if, guard)) = local_pp.last_mut() {
                            if stack.len() != *depth_at_if {
                                self.skip_preproc_branch_to_endif();
                                local_pp.pop();
                                continue;
                            }
                            *guard = cpp_guard;
                        }
                        if self.should_skip_guard(cpp_guard) {
                            self.skip_preproc_arm_to_sibling_or_endif();
                        }
                    }
                    TokenKind::PreprocElse => {
                        self.pos += 1;
                        let mut skip_arm = false;
                        if let Some((depth_at_if, guard)) = local_pp.last_mut() {
                            if stack.len() != *depth_at_if {
                                self.skip_preproc_branch_to_endif();
                                local_pp.pop();
                                continue;
                            }
                            let next = Self::else_guard(*guard);
                            *guard = next;
                            skip_arm = self.should_skip_guard(next);
                        }
                        if skip_arm {
                            self.skip_preproc_arm_to_sibling_or_endif();
                        }
                    }
                    TokenKind::PreprocEndif => {
                        local_pp.pop();
                        self.pos += 1;
                    }
                    _ => {}
                }
                continue;
            }

            if let Some(ref mut v) = out {
                v.push(self.pos);
            }
            match kind {
                TokenKind::LParen | TokenKind::LBracket | TokenKind::LBrace => {
                    let expected = match kind {
                        TokenKind::LParen => TokenKind::RParen,
                        TokenKind::LBracket => TokenKind::RBracket,
                        _ => TokenKind::RBrace,
                    };
                    stack.push(expected);
                    if self.scopes.len().saturating_add(stack.len()) > MAX_NESTING_DEPTH {
                        return Err(nesting_cap_err());
                    }
                    self.pos += 1;
                }
                TokenKind::RParen | TokenKind::RBracket | TokenKind::RBrace => {
                    if stack.last() == Some(&kind) {
                        stack.pop();
                        self.pos += 1;
                        if stack.is_empty() {
                            let end_out = out.as_ref().map_or(self.pos, |v| v.len());
                            return Ok(Some((start_out, end_out)));
                        }
                    } else {
                        return Err(FileOutcome::ParseError("mismatched delimiter".to_owned()));
                    }
                }
                _ => self.pos += 1,
            }
        }
        Err(FileOutcome::ParseError("unterminated delimiter at end of file".to_owned()))
    }

    fn skip_angle_brackets(&mut self) -> Result<Option<usize>, FileOutcome> {
        if !self.peek().is_some_and(|t| t.kind() == TokenKind::LAngle) {
            return Ok(None);
        }
        let mut tracker = DepthTracker::default();
        while let Some(tok) = self.peek() {
            match tok.kind() {
                TokenKind::LParen | TokenKind::LBracket | TokenKind::LBrace => {
                    tracker.step_delim(tok.kind(), self.scopes.len())?;
                    self.pos += 1;
                }
                TokenKind::RParen | TokenKind::RBracket | TokenKind::RBrace => {
                    if tracker.delim == 0 {
                        return Ok(Some(tok.span().start));
                    }
                    tracker.step_delim(tok.kind(), self.scopes.len())?;
                    self.pos += 1;
                }
                TokenKind::LAngle if tracker.delim == 0 => {
                    let opens_nested = tracker.angle == 0
                        || (self.pos > 0
                            && matches!(
                                self.tokens[self.pos - 1].kind(),
                                TokenKind::Ident
                                    | TokenKind::ColonColon
                                    | TokenKind::RAngle
                                    | TokenKind::RShift
                            ));
                    if opens_nested {
                        tracker.step_angle(TokenKind::LAngle)?;
                    }
                    self.pos += 1;
                }
                TokenKind::RAngle if tracker.delim == 0 => {
                    tracker.angle = tracker.angle.saturating_sub(1);
                    self.pos += 1;
                    if tracker.angle == 0 {
                        return Ok(Some(tok.span().end));
                    }
                }
                TokenKind::RShift if tracker.delim == 0 => {
                    self.pos += 1;
                    if tracker.angle <= 2 {
                        return Ok(Some(tok.span().end));
                    }
                    tracker.angle -= 2;
                }
                TokenKind::Semi if tracker.delim == 0 => {
                    return Ok(Some(tok.span().start));
                }
                _ => self.pos += 1,
            }
        }
        Ok(None)
    }

    fn skip_to_semi(&mut self) -> Result<Option<usize>, FileOutcome> {
        let mut tracker = DepthTracker::default();
        while let Some(tok) = self.peek() {
            if tok.kind().is_preproc() {
                self.try_handle_preproc(tok)?;
                continue;
            }
            match tok.kind() {
                TokenKind::Semi if tracker.delim == 0 => {
                    self.pos += 1;
                    return Ok(Some(tok.span().end));
                }
                TokenKind::RBrace if tracker.delim == 0 => return Ok(None),
                TokenKind::LParen
                | TokenKind::LBracket
                | TokenKind::LBrace
                | TokenKind::RParen
                | TokenKind::RBracket
                | TokenKind::RBrace => {
                    tracker.step_delim(tok.kind(), self.scopes.len())?;
                    self.pos += 1;
                }
                _ => self.pos += 1,
            }
        }
        Ok(None)
    }

    fn skip_statement_or_block(&mut self, fail_on_eof: bool) -> Result<(), FileOutcome> {
        let mut tracker = DepthTracker::default();
        while let Some(tok) = self.peek() {
            if tok.kind().is_preproc() {
                self.try_handle_preproc(tok)?;
                continue;
            }
            match tok.kind() {
                TokenKind::Semi if tracker.delim == 0 => {
                    self.pos += 1;
                    return Ok(());
                }
                TokenKind::LBrace if tracker.delim == 0 => {
                    let _ = self.skip_function_body()?;
                    return Ok(());
                }
                TokenKind::RBrace if tracker.delim == 0 => return Ok(()),
                TokenKind::LParen
                | TokenKind::LBracket
                | TokenKind::RParen
                | TokenKind::RBracket => {
                    tracker.step_delim(tok.kind(), self.scopes.len())?;
                    self.pos += 1;
                }
                _ => self.pos += 1,
            }
        }
        if fail_on_eof {
            return Err(FileOutcome::ParseError(
                "unterminated declaration at end of file".to_owned(),
            ));
        }
        Ok(())
    }
}

fn push_unique(mods: &mut Vec<String>, value: &str) {
    if !mods.iter().any(|m| m == value) {
        mods.push(value.to_owned());
    }
}

fn is_all_caps(s: &str) -> bool {
    s.len() >= 2
        && s.bytes().any(|b| b.is_ascii_uppercase())
        && !s.bytes().any(|b| b.is_ascii_lowercase())
}

/// General macro-like identifier predicate: either pure `ALL_CAPS` (`FMT_API`, `ZSTDLIB_API`)
/// or prefix-plus-`ALL_CAPS` suffix after `_` (`_Py_ANONYMOUS`, `PyObject_HEAD`,
/// `Py_GCC_ATTRIBUTE`, `Py_DEPRECATED`, `Gtk_EXPORT`), with zero repo-specific substrings.
fn is_macro_like_ident(s: &str) -> bool {
    if is_all_caps(s) {
        return true;
    }
    if let Some((_, suffix)) = s.rsplit_once('_') {
        return is_all_caps(suffix);
    }
    false
}

fn is_decl_introducer(word: &str, is_cpp: bool) -> bool {
    matches!(
        word,
        "struct" | "union" | "enum" | "typedef" | "extern" | "static_assert" | "_Static_assert"
    ) || (is_cpp
        && matches!(
            word,
            "namespace"
                | "template"
                | "class"
                | "using"
                | "concept"
                | "virtual"
                | "explicit"
                | "export"
                | "friend"
        ))
}

fn is_dialect_keyword(s: &str, is_cpp: bool) -> bool {
    is_c_keyword(s) || (is_cpp && is_cpp_only_keyword(s))
}

fn is_c_keyword(s: &str) -> bool {
    matches!(
        s,
        "auto"
            | "bool"
            | "break"
            | "case"
            | "char"
            | "const"
            | "constexpr"
            | "continue"
            | "default"
            | "do"
            | "double"
            | "else"
            | "enum"
            | "extern"
            | "false"
            | "float"
            | "for"
            | "goto"
            | "if"
            | "inline"
            | "int"
            | "long"
            | "nullptr"
            | "register"
            | "restrict"
            | "return"
            | "short"
            | "signed"
            | "sizeof"
            | "static"
            | "static_assert"
            | "struct"
            | "switch"
            | "thread_local"
            | "true"
            | "typedef"
            | "typeof"
            | "union"
            | "unsigned"
            | "void"
            | "volatile"
            | "while"
            | "_Alignas"
            | "_Atomic"
            | "_Bool"
            | "_Complex"
            | "_Noreturn"
            | "_Static_assert"
            | "_Thread_local"
    )
}

fn is_cpp_only_keyword(s: &str) -> bool {
    matches!(
        s,
        "alignas"
            | "alignof"
            | "catch"
            | "char8_t"
            | "char16_t"
            | "char32_t"
            | "class"
            | "concept"
            | "consteval"
            | "constinit"
            | "decltype"
            | "delete"
            | "explicit"
            | "export"
            | "friend"
            | "mutable"
            | "namespace"
            | "new"
            | "noexcept"
            | "operator"
            | "private"
            | "protected"
            | "public"
            | "requires"
            | "template"
            | "this"
            | "throw"
            | "try"
            | "typeid"
            | "typename"
            | "using"
            | "virtual"
            | "wchar_t"
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::structure::classify_c_or_cpp_header;

    fn extract(lang: StructureLanguage, src: &str) -> FileStructure {
        match CCppExtractor.extract(lang, src.as_bytes(), &ExtractionLimits::default()) {
            FileOutcome::Admitted(s) => s,
            other => panic!("expected Admitted, got {other:?}"),
        }
    }

    #[test]
    fn extracts_c_structs_typedefs_enums_macros_and_functions() {
        let src = r#"
#ifndef DEMO_H
#define DEMO_H

#include <stdint.h>
#include "local.h"

#define MAX_ITEMS 128
#define CLAMP(x, lo, hi) ((x) < (lo) ? (lo) : ((x) > (hi) ? (hi) : (x)))

#ifdef __cplusplus
extern "C" {
#endif

typedef struct {
    int x;
    int y;
    unsigned flags : 3;
    int (*on_change)(int old_v, int new_v);
} Point;

typedef struct _Node {
    Point pos;
    struct _Node *next;
} Node;

typedef enum {
    COLOR_RED = 1,
    COLOR_GREEN,
    COLOR_BLUE
} Color;

typedef int (*callback_t)(int, void *);

const int DEFAULT_LIMIT = 64;

struct ForwardOnly;
struct ForwardOnly *make_forward(void);

PyAPI_FUNC(Node *) node_create(int x, int y);

static inline int point_sum(const Point *p) {
    return p->x + p->y;
}

#ifdef __cplusplus
}
#endif
#endif
"#;
        let s = extract(StructureLanguage::C, src);
        let imports: Vec<&str> = s
            .relations
            .iter()
            .filter(|r| r.kind == RelationKind::Imports)
            .map(|r| r.target.as_str())
            .collect();
        assert_eq!(imports, vec!["<stdint.h>", "local.h"]);

        assert!(!s.entities.iter().any(|e| e.name == "DEMO_H"));
        assert!(s.entities.iter().any(|e| e.kind == EntityKind::Constant && e.name == "MAX_ITEMS"));
        assert!(s.entities.iter().any(|e| e.kind == EntityKind::Function && e.name == "CLAMP"));

        let point_idx = s
            .entities
            .iter()
            .position(|e| e.kind == EntityKind::Struct && e.name == "Point")
            .expect("Point struct");
        let point_fields: Vec<&str> = s
            .entities
            .iter()
            .filter(|e| e.kind == EntityKind::Field && e.parent == Some(point_idx))
            .map(|e| e.name.as_str())
            .collect();
        assert_eq!(point_fields, vec!["x", "y", "flags", "on_change"]);

        assert!(s.entities.iter().any(|e| e.kind == EntityKind::Struct && e.name == "_Node"));
        assert!(s.entities.iter().any(|e| e.kind == EntityKind::TypeAlias && e.name == "Node"));
        assert!(
            s.entities.iter().any(|e| e.kind == EntityKind::TypeAlias && e.name == "callback_t")
        );

        let color_idx = s
            .entities
            .iter()
            .position(|e| e.kind == EntityKind::Enum && e.name == "Color")
            .expect("Color enum");
        let enumerators: Vec<&str> = s
            .entities
            .iter()
            .filter(|e| e.kind == EntityKind::Field && e.parent == Some(color_idx))
            .map(|e| e.name.as_str())
            .collect();
        assert_eq!(enumerators, vec!["COLOR_RED", "COLOR_GREEN", "COLOR_BLUE"]);

        assert!(!s.entities.iter().any(|e| e.name == "ForwardOnly"));
        assert!(
            s.entities.iter().any(|e| e.kind == EntityKind::Function && e.name == "make_forward")
        );
        assert!(
            s.entities.iter().any(|e| e.kind == EntityKind::Function && e.name == "node_create")
        );
        assert!(s.entities.iter().any(|e| e.kind == EntityKind::Function && e.name == "point_sum"));
        assert!(
            s.entities.iter().any(|e| e.kind == EntityKind::Constant && e.name == "DEFAULT_LIMIT")
        );
    }

    #[test]
    fn extracts_cpp_namespaces_classes_inheritance_templates_concepts_and_out_of_line_methods() {
        let src = r#"
#include <vector>
#include "base.hpp"

namespace app::core {

template <typename T>
concept Hashable = requires(T a) { a.hash(); };

using Index = unsigned long;

enum class Status : int {
    Ok = 0,
    Failed = 1,
};

class API_EXPORT Widget : public Base, virtual protected ns::Mixin<int, std::pair<int, int>> {
public:
    using Callback = void (*)(int);
    static constexpr int kVersion = 2;

    explicit Widget(int id) : id_(id) {}
    ~Widget() override;

    virtual void draw() const noexcept = 0;
    bool operator==(const Widget &other) const;
    auto size() const -> Index { return 1; }

private:
    int id_;
    std::vector<int> items_;
};

Widget::~Widget() {}
bool Widget::operator==(const Widget &other) const { return id_ == other.id_; }

} // namespace app::core
"#;
        let s = extract(StructureLanguage::Cpp, src);
        let app_idx = s
            .entities
            .iter()
            .position(|e| e.kind == EntityKind::Namespace && e.name == "app")
            .expect("app namespace");
        let core_idx = s
            .entities
            .iter()
            .position(|e| {
                e.kind == EntityKind::Namespace && e.name == "core" && e.parent == Some(app_idx)
            })
            .expect("core nested namespace");
        assert!(s.entities.iter().any(|e| {
            e.kind == EntityKind::Trait && e.name == "Hashable" && e.parent == Some(core_idx)
        }));
        assert!(s.entities.iter().any(|e| {
            e.kind == EntityKind::TypeAlias && e.name == "Index" && e.parent == Some(core_idx)
        }));
        assert!(s.entities.iter().any(|e| {
            e.kind == EntityKind::Enum
                && e.name == "Status"
                && e.modifiers.iter().any(|m| m == "scoped")
        }));

        let widget_idx = s
            .entities
            .iter()
            .position(|e| e.kind == EntityKind::Class && e.name == "Widget")
            .expect("Widget class");
        let inherits: Vec<&str> = s
            .relations
            .iter()
            .filter(|r| r.kind == RelationKind::Inherits && r.source == Some(widget_idx))
            .map(|r| r.target.as_str())
            .collect();
        assert_eq!(inherits, vec!["Base", "ns::Mixin<int, std::pair<int, int>>"]);

        assert!(s.entities.iter().any(|e| {
            e.kind == EntityKind::Constructor && e.name == "Widget" && e.parent == Some(widget_idx)
        }));
        assert!(s.entities.iter().any(|e| {
            e.kind == EntityKind::Method
                && e.name == "~Widget"
                && e.parent == Some(widget_idx)
                && e.modifiers.iter().any(|m| m == "destructor")
        }));
        assert!(s.entities.iter().any(|e| {
            e.kind == EntityKind::Method && e.name == "draw" && e.parent == Some(widget_idx)
        }));
        assert!(s.entities.iter().any(|e| {
            e.kind == EntityKind::Method && e.name == "operator==" && e.parent == Some(widget_idx)
        }));
        assert!(s.entities.iter().any(|e| {
            e.kind == EntityKind::Method && e.name == "size" && e.parent == Some(widget_idx)
        }));
        assert!(s.entities.iter().any(|e| {
            e.kind == EntityKind::Constant && e.name == "kVersion" && e.parent == Some(widget_idx)
        }));
        assert!(s.entities.iter().any(|e| {
            e.kind == EntityKind::Field && e.name == "id_" && e.parent == Some(widget_idx)
        }));
        assert!(s.entities.iter().any(|e| {
            e.kind == EntityKind::Method
                && e.name == "Widget::~Widget"
                && e.modifiers.iter().any(|m| m == "out_of_line")
        }));
        assert!(s.entities.iter().any(|e| {
            e.kind == EntityKind::Method
                && e.name == "Widget::operator=="
                && e.modifiers.iter().any(|m| m == "out_of_line")
        }));
    }

    #[test]
    fn handles_if_zero_and_split_ifdef_braces_and_raw_strings() {
        let src = r#"
#if 0
void dead_func(void) {
    struct Dead {};
}
#endif

#ifdef _WIN32
int split_fn(int a) {
#else
int split_fn(int a, int b) {
#endif
#ifdef INNER
    if (a > 0) {
#else
    if (a < 0) {
#endif
        const char *raw = R"delim(void fake_in_raw() { })delim";
        int million = 1'000'000;
        return a + million;
    }
    return 0;
}

void after_split(void) {}
"#;
        let s = extract(StructureLanguage::Cpp, src);
        let fns: Vec<&str> = s
            .entities
            .iter()
            .filter(|e| e.kind == EntityKind::Function)
            .map(|e| e.name.as_str())
            .collect();
        assert_eq!(fns, vec!["split_fn", "after_split"]);
    }

    #[test]
    fn rejects_macro_invocations_and_direct_init_vars_as_functions() {
        let src = r#"
_Py_DECLARE_STR(err_msg, "bad input");
static_assert(sizeof(int) >= 4, "32-bit int");
std::vector<int> global_vec(10, 0);
Foo global_foo("abc", 42);
int real_proto(int a, const char *b);
"#;
        let s = extract(StructureLanguage::Cpp, src);
        let fns: Vec<&str> = s
            .entities
            .iter()
            .filter(|e| e.kind == EntityKind::Function)
            .map(|e| e.name.as_str())
            .collect();
        assert_eq!(fns, vec!["real_proto"]);
    }

    #[test]
    fn classifies_c_and_cpp_headers_accurately() {
        assert_eq!(
            classify_c_or_cpp_header(
                b"#ifdef __cplusplus\nextern \"C\" {\n#endif\nstruct pid_namespace { int id; };\n#ifdef __cplusplus\n}\n#endif\n"
            ),
            StructureLanguage::C
        );
        assert_eq!(
            classify_c_or_cpp_header(
                b"#define WRAP_CPP \\\n  template <class T> struct X {};\nint c_only(void);\n"
            ),
            StructureLanguage::C
        );
        assert_eq!(
            classify_c_or_cpp_header(b"namespace demo {\nclass Widget : public Base {};\n}\n"),
            StructureLanguage::Cpp
        );
        assert_eq!(
            classify_c_or_cpp_header(b"class Foo {\n public:\n  void bar() override;\n};\n"),
            StructureLanguage::Cpp
        );
    }

    #[test]
    fn caps_deeply_nested_adversarial_input_without_stack_overflow() {
        let mut src = String::new();
        for _ in 0..400 {
            src.push_str("namespace a { ");
        }
        for _ in 0..400 {
            src.push_str("} ");
        }
        let outcome = CCppExtractor.extract(
            StructureLanguage::Cpp,
            src.as_bytes(),
            &ExtractionLimits::default(),
        );
        assert!(matches!(outcome, FileOutcome::Capped(_)), "got {outcome:?}");
    }

    #[test]
    fn handles_real_world_corpus_idioms_from_cpython_fmt_and_electron() {
        let c_src = r"
struct _object {
    _Py_ANONYMOUS union {
        int64_t ob_refcnt_full;
        struct {
            uint32_t ob_refcnt;
            uint16_t ob_flags;
        };
        _Py_ALIGNED_DEF(8, char) _aligner;
    };
    _Py_ALIGNED_DEF(8, uintptr_t) ob_tid;
    PyTypeObject *ob_type;
};
struct PyListObject {
    PyObject_VAR_HEAD
    PyObject **ob_item;
};
int (getchar_impl)(void) { return 0; }
";
        let cs = extract(StructureLanguage::C, c_src);
        let obj_idx = cs
            .entities
            .iter()
            .position(|e| e.kind == EntityKind::Struct && e.name == "_object")
            .expect("_object struct");
        let obj_fields: Vec<&str> = cs
            .entities
            .iter()
            .filter(|e| e.kind == EntityKind::Field && e.parent == Some(obj_idx))
            .map(|e| e.name.as_str())
            .collect();
        assert_eq!(
            obj_fields,
            vec!["ob_refcnt_full", "ob_refcnt", "ob_flags", "_aligner", "ob_tid", "ob_type"]
        );
        let list_idx = cs
            .entities
            .iter()
            .position(|e| e.kind == EntityKind::Struct && e.name == "PyListObject")
            .expect("PyListObject struct");
        let list_fields: Vec<&str> = cs
            .entities
            .iter()
            .filter(|e| e.kind == EntityKind::Field && e.parent == Some(list_idx))
            .map(|e| e.name.as_str())
            .collect();
        assert_eq!(list_fields, vec!["ob_item"]);
        assert!(
            cs.entities.iter().any(|e| e.kind == EntityKind::Function && e.name == "getchar_impl")
        );

        let cpp_src = r"
module;
#include <cstdint>
export module demo.mod;
import <string>;
import demo.sub;

FMT_BEGIN_NAMESPACE
FMT_BEGIN_EXPORT

enum class color : uint32_t {
    alice_blue = 0xF0F8FF,
    black = 0x000000,
};

class App {
public:
    App(const App&) = delete;
    App& operator=(const App&) = delete;
    operator bool() const noexcept { return true; }
};

int (test::fileno)(void *stream) { return 0; }

void App::
    OnReady() {}

template FMT_API auto helper(int x) -> int;

FMT_END_EXPORT
FMT_END_NAMESPACE
";
        let cpps = extract(StructureLanguage::Cpp, cpp_src);
        assert!(cpps.entities.iter().any(|e| {
            e.kind == EntityKind::Namespace
                && e.name == "demo.mod"
                && e.modifiers.iter().any(|m| m == "module")
                && e.modifiers.iter().any(|m| m == "export")
        }));
        let imports: Vec<&str> = cpps
            .relations
            .iter()
            .filter(|r| r.kind == RelationKind::Imports)
            .map(|r| r.target.as_str())
            .collect();
        assert_eq!(imports, vec!["<cstdint>", "<string>", "demo.sub"]);
        assert!(cpps.entities.iter().any(|e| e.kind == EntityKind::Enum && e.name == "color"));
        assert!(
            cpps.entities.iter().any(|e| e.kind == EntityKind::Field && e.name == "alice_blue")
        );
        assert!(
            cpps.entities.iter().any(|e| e.kind == EntityKind::Method && e.name == "operator=")
        );
        assert!(
            cpps.entities.iter().any(|e| e.kind == EntityKind::Method && e.name == "test::fileno")
        );
        assert!(
            cpps.entities.iter().any(|e| e.kind == EntityKind::Method && e.name == "App::OnReady")
        );
        assert!(!cpps.entities.iter().any(|e| e.name == "helper"));
    }

    #[test]
    fn c_dialect_allows_cpp_keywords_as_field_and_function_names() {
        let src = r"
struct device {
    struct device_class *class;
    void *private;
    int namespace;
    int template;
};
int using(int class) { return class; }
";
        let s = extract(StructureLanguage::C, src);
        let dev_idx = s
            .entities
            .iter()
            .position(|e| e.kind == EntityKind::Struct && e.name == "device")
            .expect("device struct");
        let fields: Vec<&str> = s
            .entities
            .iter()
            .filter(|e| e.kind == EntityKind::Field && e.parent == Some(dev_idx))
            .map(|e| e.name.as_str())
            .collect();
        assert_eq!(fields, vec!["class", "private", "namespace", "template"]);
        assert!(s.entities.iter().any(|e| e.kind == EntityKind::Function && e.name == "using"));
    }

    #[test]
    fn nested_if_zero_inside_ifdef_preserves_outer_branch_and_parentage() {
        let src = r"
#ifdef A
struct S {
#if 0
int hidden;
#else
int live;
#endif
#else
struct S {
#endif
int value;
};
int after();
";
        let s = extract(StructureLanguage::Cpp, src);
        let structs: Vec<_> =
            s.entities.iter().enumerate().filter(|(_, e)| e.kind == EntityKind::Struct).collect();
        assert_eq!(structs.len(), 1, "entities: {:?}", s.entities);
        let (s_idx, s_ent) = structs[0];
        assert_eq!(s_ent.name, "S");
        assert_eq!(s_ent.parent, None);
        assert!(src[s_ent.byte_span.start..s_ent.byte_span.end].ends_with("};"));

        let fields: Vec<(&str, Option<usize>)> = s
            .entities
            .iter()
            .filter(|e| e.kind == EntityKind::Field)
            .map(|e| (e.name.as_str(), e.parent))
            .collect();
        assert_eq!(fields, vec![("live", Some(s_idx)), ("value", Some(s_idx))]);

        let after = s.entities.iter().find(|e| e.name == "after").expect("after function");
        assert_eq!(after.kind, EntityKind::Function);
        assert_eq!(after.parent, None);

        let fn_src = r"
#ifdef A
int f(int x) {
#if 0
    int dead = 1;
#else
    int live = 2;
#endif
#else
int f(int x, int y) {
#endif
    return x;
}
void g(void) {}
";
        let fs = extract(StructureLanguage::C, fn_src);
        let names: Vec<&str> = fs.entities.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, vec!["f", "g"]);
    }

    #[test]
    fn fails_closed_on_truncated_eof_delimiters_strings_and_declarations() {
        for (lang, bad) in [
            (StructureLanguage::C, "typedef struct { int x;"),
            (StructureLanguage::C, "int f(void) {"),
            (StructureLanguage::C, "const char *s = \"unterminated"),
            (StructureLanguage::Cpp, "const char c = 'x"),
            (StructureLanguage::C, "typedef int A, B"),
            (StructureLanguage::C, "const int A = 1, B = 2"),
            (StructureLanguage::Cpp, "namespace a { int x;"),
            (StructureLanguage::Cpp, "void f(int a"),
            // Review A A6: unclosed `#if` / `#ifdef` at EOF fails closed.
            (StructureLanguage::C, "int a(void);\n#if 0\nint b(void);\n"),
            (StructureLanguage::C, "int ok(void);\n#ifdef FOO\nint inside(void);\n"),
            // Review B B12: truncated catch handler, explicit instantiation, and static_assert.
            (StructureLanguage::Cpp, "int f() try { return 1; } catch (...)"),
            (StructureLanguage::Cpp, "int ok();\ntemplate class Foo<int>"),
            (StructureLanguage::Cpp, "int ok();\ntemplate void bar<int>(int)"),
            (StructureLanguage::Cpp, "int ok();\nstatic_assert"),
            (StructureLanguage::Cpp, "int ok();\nstatic_assert(1)"),
            // Review D D3: unclosed inner heterogeneous delimiters fail closed.
            (StructureLanguage::C, "void f( { { { { );\nint ok(void);"),
            (StructureLanguage::C, "void f( [ [ [ [ );\nint ok(void);"),
            (StructureLanguage::Cpp, "int a{ ( ( ( ( };\nint ok();"),
        ] {
            let outcome = CCppExtractor.extract(lang, bad.as_bytes(), &ExtractionLimits::default());
            assert!(
                matches!(outcome, FileOutcome::ParseError(_)),
                "expected ParseError for `{bad}`, got {outcome:?}"
            );
        }
    }

    #[test]
    fn c_mode_skips_cpp_only_cplusplus_guards_while_keeping_extern_c_and_trailing_decls() {
        let src = r"
int f(void);
#ifdef __cplusplus
namespace helper { void g(); }
#endif
#ifndef __cplusplus
int c_branch(void);
#else
namespace helper2 { class Y {}; }
#endif
int after(void);
";
        let s = extract(StructureLanguage::C, src);
        let names: Vec<&str> = s.entities.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, vec!["f", "c_branch", "after"]);
    }

    #[test]
    fn separates_record_tags_from_by_value_fields_vars_and_brace_initializers() {
        let c_src = r"
struct Node { int x; };
union U { int y; };
struct Outer {
    struct Node node;
    union U u;
    int tail;
};
extern const struct Node n;
";
        let cs = extract(StructureLanguage::C, c_src);
        let outer_idx = cs
            .entities
            .iter()
            .position(|e| e.kind == EntityKind::Struct && e.name == "Outer")
            .expect("Outer");
        let fields: Vec<&str> = cs
            .entities
            .iter()
            .filter(|e| e.kind == EntityKind::Field && e.parent == Some(outer_idx))
            .map(|e| e.name.as_str())
            .collect();
        assert_eq!(fields, vec!["node", "u", "tail"]);
        assert!(cs.entities.iter().any(|e| e.kind == EntityKind::Constant && e.name == "n"));

        let cpp_src = r#"
struct Foo { int a; };
struct Foo x{1};
class FMT_SO_VISIBILITY("default") format_error : public std::runtime_error {
public:
    FMT_CONSTEXPR format_error() {}
};
template <typename T>
struct OuterTpl<T>::Inner {
    int k;
};
"#;
        let cpps = extract(StructureLanguage::Cpp, cpp_src);
        assert!(!cpps.entities.iter().any(|e| e.kind == EntityKind::Struct && e.name == "x"));
        let fe_idx = cpps
            .entities
            .iter()
            .position(|e| e.kind == EntityKind::Class && e.name == "format_error")
            .expect("format_error");
        assert!(cpps.relations.iter().any(|r| {
            r.kind == RelationKind::Inherits
                && r.source == Some(fe_idx)
                && r.target == "std::runtime_error"
        }));
        assert!(cpps.entities.iter().any(|e| {
            e.kind == EntityKind::Constructor
                && e.name == "format_error"
                && e.parent == Some(fe_idx)
        }));
        assert!(
            cpps.entities
                .iter()
                .any(|e| e.kind == EntityKind::Struct && e.name == "OuterTpl<T>::Inner")
        );
    }

    #[test]
    fn handles_callables_typedefs_rvalue_refs_trailing_attrs_and_c_keywords() {
        let c_src = r"
typedef void handler(void *context);
static _Atomic(int) counter;
int first(void), second(void);
void (*signal(int n, void (*cb)(int)))(int);
int (*get_arr(int n))[4];
int new(void);
int catch(void);
int noexcept(void);
int my_printf(const char *fmt, ...) __attribute__((format(printf, 1, 2)));
int my_api(const char *fmt, ...) Py_GCC_ATTRIBUTE((format(printf, 1, 2)));
typedef int operator;
operator add_vals(int a, int b) { return a + b; }
struct S {
    const TYPE_MACRO(int) my_field;
    int last_digit FMT_ZMIJ_DEFAULT(0);
};
";
        let cs = extract(StructureLanguage::C, c_src);
        let aliases: Vec<&str> = cs
            .entities
            .iter()
            .filter(|e| e.kind == EntityKind::TypeAlias)
            .map(|e| e.name.as_str())
            .collect();
        assert_eq!(aliases, vec!["handler", "operator"]);

        let fns: Vec<&str> = cs
            .entities
            .iter()
            .filter(|e| e.kind == EntityKind::Function)
            .map(|e| e.name.as_str())
            .collect();
        assert_eq!(
            fns,
            vec![
                "first",
                "second",
                "signal",
                "get_arr",
                "new",
                "catch",
                "noexcept",
                "my_printf",
                "my_api",
                "add_vals",
            ]
        );
        assert!(!cs.entities.iter().any(|e| e.name == "fmt" || e.name == "_Atomic"));
        let s_idx = cs.entities.iter().position(|e| e.name == "S").expect("S");
        let s_fields: Vec<&str> = cs
            .entities
            .iter()
            .filter(|e| e.kind == EntityKind::Field && e.parent == Some(s_idx))
            .map(|e| e.name.as_str())
            .collect();
        assert_eq!(s_fields, vec!["my_field", "last_digit"]);

        let cpp_src = r#"
typedef int FnNoexcept(int) noexcept;
void take_rval(std::string&& s);
void take_const_rval(const std::string&&);
struct M {
    M(M&&);
    void push(int&& x);
    void f(), g();
    operator bool() const;
    friend bool operator==(const M&, const M&) { return true; }
    M& operator,(int x) { return *this; }
    operator int(*)(int)() { return nullptr; }
    int real_field;
};
namespace ns { void free_fn(); void foo(int); }
void ns::free_fn() {}
void ns::foo(int x) {}
decltype(M::operator+(a)) real_func(int x) { return 0; }
bool M::operator == (const M&) const { return true; }
long double operator "" _m(long double v) { return v; }
"#;
        let cpps = extract(StructureLanguage::Cpp, cpp_src);
        assert!(
            cpps.entities.iter().any(|e| e.kind == EntityKind::TypeAlias && e.name == "FnNoexcept")
        );
        assert!(
            cpps.entities.iter().any(|e| e.kind == EntityKind::Function && e.name == "take_rval")
        );
        assert!(
            cpps.entities
                .iter()
                .any(|e| e.kind == EntityKind::Function && e.name == "take_const_rval")
        );
        let m_idx = cpps.entities.iter().position(|e| e.name == "M").expect("M");
        assert!(cpps.entities.iter().any(|e| {
            e.kind == EntityKind::Constructor && e.name == "M" && e.parent == Some(m_idx)
        }));
        assert!(cpps.entities.iter().any(|e| {
            e.kind == EntityKind::Method && e.name == "push" && e.parent == Some(m_idx)
        }));
        assert!(
            cpps.entities.iter().any(|e| {
                e.kind == EntityKind::Method && e.name == "f" && e.parent == Some(m_idx)
            })
        );
        assert!(
            cpps.entities.iter().any(|e| {
                e.kind == EntityKind::Method && e.name == "g" && e.parent == Some(m_idx)
            })
        );
        assert!(cpps.entities.iter().any(|e| {
            e.kind == EntityKind::Method && e.name == "operator bool" && e.parent == Some(m_idx)
        }));
        assert!(cpps.entities.iter().any(|e| {
            e.kind == EntityKind::Function
                && e.name == "operator=="
                && e.modifiers.iter().any(|m| m == "friend")
        }));
        assert!(cpps.entities.iter().any(|e| {
            e.kind == EntityKind::Method && e.name == "operator," && e.parent == Some(m_idx)
        }));
        assert!(cpps.entities.iter().any(|e| {
            e.kind == EntityKind::Field && e.name == "real_field" && e.parent == Some(m_idx)
        }));
        assert!(cpps.entities.iter().any(|e| {
            e.kind == EntityKind::Function
                && e.name == "ns::free_fn"
                && e.modifiers.iter().any(|m| m == "out_of_line")
        }));
        assert!(
            cpps.entities.iter().any(|e| { e.kind == EntityKind::Function && e.name == "ns::foo" })
        );
        assert!(
            cpps.entities.iter().any(|e| e.kind == EntityKind::Function && e.name == "real_func")
        );
        assert!(
            cpps.entities.iter().any(|e| e.kind == EntityKind::Method && e.name == "M::operator==")
        );
        assert!(
            cpps.entities
                .iter()
                .any(|e| e.kind == EntityKind::Function && e.name == "operator\"\"_m")
        );
    }

    #[test]
    fn handles_requires_clauses_template_comparisons_ctor_brace_init_and_try_blocks() {
        let src = r"
template<class T> requires true T identity(T value) { return value; }
int after();

template<int N> struct B {};
struct C : B<(1 < 2)> {};

template <bool B = 1 < 2> struct TplLt { int v; };

template <typename T>
T f_trail(T x) requires requires(T a) { a + a; } {
    return x;
}

struct S {
    int x;
    S() : x{1} {
        x = 2;
    }
};

int try_fn(int v) try {
    return v;
} catch (...) {
    return 0;
}
int after_try(int a) { return a; }

struct InlineRet { int r; } make_inline(void) {
    struct InlineRet d = {1};
    return d;
}
int after_inline(void) { return 0; }
";
        let s = extract(StructureLanguage::Cpp, src);
        let id = s.entities.iter().find(|e| e.name == "identity").expect("identity");
        assert_eq!(id.kind, EntityKind::Function);
        let after = s.entities.iter().find(|e| e.name == "after").expect("after");
        assert!(!after.modifiers.iter().any(|m| m == "template"));
        assert!(after.byte_span.start > id.byte_span.end);

        let c_idx = s.entities.iter().position(|e| e.name == "C").expect("C");
        assert!(s.relations.iter().any(|r| {
            r.kind == RelationKind::Inherits && r.source == Some(c_idx) && r.target == "B<(1 < 2)>"
        }));
        assert!(s.entities.iter().any(|e| e.kind == EntityKind::Struct && e.name == "TplLt"));

        let f_trail = s.entities.iter().find(|e| e.name == "f_trail").expect("f_trail");
        assert!(src[f_trail.byte_span.start..f_trail.byte_span.end].contains("return x;"));

        let ctor = s
            .entities
            .iter()
            .find(|e| e.kind == EntityKind::Constructor && e.name == "S")
            .expect("S ctor");
        assert!(src[ctor.byte_span.start..ctor.byte_span.end].contains("x = 2;"));

        let try_fn = s.entities.iter().find(|e| e.name == "try_fn").expect("try_fn");
        assert!(src[try_fn.byte_span.start..try_fn.byte_span.end].contains("return 0;"));
        assert!(s.entities.iter().any(|e| e.name == "after_try"));
        assert!(s.entities.iter().any(|e| e.name == "InlineRet"));
        assert!(s.entities.iter().any(|e| e.name == "make_inline"));
        assert!(s.entities.iter().any(|e| e.name == "after_inline"));
    }

    #[test]
    fn handles_line_splices_in_names_includes_and_block_comments() {
        let src =
            "#inc\\\nlude <std\\\nio.h>\n/* comment *\\\n/ int do_\\\nwork(void) { return 0; }\n";
        let s = extract(StructureLanguage::C, src);
        let imports: Vec<&str> = s.relations.iter().map(|r| r.target.as_str()).collect();
        assert_eq!(imports, vec!["<stdio.h>"]);
        let fn_ent = s.entities.iter().find(|e| e.kind == EntityKind::Function).expect("do_work");
        assert_eq!(fn_ent.name, "do_work");
    }

    #[test]
    fn handles_c_const_pointers_modifiers_anonymous_fields_and_initializer_includes() {
        let c_src = r#"
const int *mutable_ptr;
int *const const_ptr = 0;
const int plain_const = 42;
struct O {
    int regular;
    struct { int x; } inner;
};
static const unsigned char table[] = {
#include "tab.h"
    0
};
"#;
        let cs = extract(StructureLanguage::C, c_src);
        let consts: Vec<&str> = cs
            .entities
            .iter()
            .filter(|e| e.kind == EntityKind::Constant)
            .map(|e| e.name.as_str())
            .collect();
        assert_eq!(consts, vec!["const_ptr", "plain_const", "table"]);
        let cp = cs.entities.iter().find(|e| e.name == "const_ptr").expect("const_ptr");
        assert!(cp.modifiers.iter().any(|m| m == "const"));

        let o_idx = cs.entities.iter().position(|e| e.name == "O").expect("O");
        let o_fields: Vec<(&str, &[String])> = cs
            .entities
            .iter()
            .filter(|e| e.kind == EntityKind::Field && e.parent == Some(o_idx))
            .map(|e| (e.name.as_str(), e.modifiers.as_slice()))
            .collect();
        assert_eq!(o_fields.len(), 2);
        assert_eq!(o_fields[0].0, "regular");
        assert!(!o_fields[0].1.iter().any(|m| m == "public"));
        assert_eq!(o_fields[1].0, "inner");
        assert!(
            cs.relations.iter().any(|r| r.kind == RelationKind::Imports && r.target == "tab.h")
        );

        let cpp_src = r"
struct S {
    static int const kC = 1;
    static constexpr int value = helper<A, B>::value;
};
";
        let cpps = extract(StructureLanguage::Cpp, cpp_src);
        let cpp_consts: Vec<&str> = cpps
            .entities
            .iter()
            .filter(|e| e.kind == EntityKind::Constant)
            .map(|e| e.name.as_str())
            .collect();
        assert_eq!(cpp_consts, vec!["kC", "value"]);
    }

    #[test]
    fn enforces_uniform_body_nesting_limit_budget_caps_and_linear_malformed_record_recovery() {
        let deep_parens =
            format!("int f(void) {{ return {}0{}; }}\n", "(".repeat(300), ")".repeat(300));
        let outcome = CCppExtractor.extract(
            StructureLanguage::C,
            deep_parens.as_bytes(),
            &ExtractionLimits::default(),
        );
        assert!(matches!(outcome, FileOutcome::Capped(_)), "got {outcome:?}");

        let tiny_limits = ExtractionLimits::default().with_per_file_limits(2, 10);
        let many_typedefs = "typedef int a, b, c, d, e;\n";
        assert!(matches!(
            CCppExtractor.extract(StructureLanguage::C, many_typedefs.as_bytes(), &tiny_limits),
            FileOutcome::Capped(_)
        ));
        let many_ns = "namespace a::b::c::d {}\n";
        assert!(matches!(
            CCppExtractor.extract(StructureLanguage::Cpp, many_ns.as_bytes(), &tiny_limits),
            FileOutcome::Capped(_)
        ));

        let anon_base = "typedef struct : Base {}; void unrelated() {}\n";
        let s = extract(StructureLanguage::Cpp, anon_base);
        assert_eq!(s.entities.len(), 1);
        assert_eq!(s.entities[0].name, "unrelated");
        assert!(s.relations.is_empty(), "orphaned relation leaked: {:?}", s.relations);

        let mal_semi = "struct a:<;".repeat(2000);
        let _ = CCppExtractor.extract(
            StructureLanguage::Cpp,
            mal_semi.as_bytes(),
            &ExtractionLimits::default(),
        );
        let mal_brace = "struct a:}".repeat(2000);
        let _ = CCppExtractor.extract(
            StructureLanguage::Cpp,
            mal_brace.as_bytes(),
            &ExtractionLimits::default(),
        );

        let c_raw_and_warn = "#define R \"p\"\nconst char *s = R\"(abc\";\n#warning don't \\\nstill warning\nint ok(void) { return 0; }\n";
        let cs = extract(StructureLanguage::C, c_raw_and_warn);
        assert!(cs.entities.iter().any(|e| e.kind == EntityKind::Function && e.name == "ok"));

        let cpython_idioms = r"
#ifdef _MSC_VER
__pragma(warning(push))
#endif
Py_DEPRECATED(3.16) PyAPI_FUNC(PyObject *) PyGen_New(PyFrameObject *);
PyAPI_DATA(const unsigned int) _Py_ctype_table[256];
PyAPI_DATA(const struct _frozen *) PyImport_FrozenModules;
static struct sipkey
ENTROPY_DEBUG(const char *label, struct sipkey entropy_128) {
    return entropy_128;
}
#ifdef _MSC_VER
__pragma(warning(pop))
#endif
";
        let ci = extract(StructureLanguage::C, cpython_idioms);
        assert!(
            ci.entities.iter().any(|e| e.kind == EntityKind::Function && e.name == "PyGen_New")
        );
        assert!(
            ci.entities.iter().any(|e| e.kind == EntityKind::Function && e.name == "ENTROPY_DEBUG")
        );
        assert!(!ci.entities.iter().any(|e| e.kind == EntityKind::Struct && e.name == "sipkey"));
        assert!(
            ci.entities
                .iter()
                .any(|e| e.kind == EntityKind::Constant && e.name == "_Py_ctype_table")
        );
        assert!(
            !ci.entities.iter().any(|e| e.name == "PyImport_FrozenModules" || e.name == "_frozen")
        );
    }

    // -----------------------------------------------------------------------
    // PR #528 Reviews A, B, C, D Permanent Regression Suite
    // -----------------------------------------------------------------------

    #[test]
    fn review_a_preproc_init_list_no_rewind_modules_cplusplus_and_dialect_gating() {
        // A1: `#ifdef` inside C++ constructor member-initializer list preserves ctor and following method.
        let a1 = r"
class Foo {
public:
    int a_;
    Foo() : a_(1)
#ifdef DEBUG
    , b_(2)
#endif
    {
        int x = 0;
    }
    void real_method();
};
";
        let s1 = extract(StructureLanguage::Cpp, a1);
        let foo_idx = s1.entities.iter().position(|e| e.name == "Foo").expect("Foo");
        assert!(s1.entities.iter().any(|e| {
            e.kind == EntityKind::Constructor && e.name == "Foo" && e.parent == Some(foo_idx)
        }));
        assert!(s1.entities.iter().any(|e| {
            e.kind == EntityKind::Method && e.name == "real_method" && e.parent == Some(foo_idx)
        }));
        assert!(!s1.entities.iter().any(|e| e.name == "b_"));

        // A2: non-callable declarator never double-emits `#define`/`#include` or leaks C++ fields.
        let a2_macro = "const int a\n#define DUP_MACRO 1\n= 5;\n";
        let s2m = extract(StructureLanguage::C, a2_macro);
        assert_eq!(s2m.entities.iter().filter(|e| e.name == "DUP_MACRO").count(), 1);
        assert_eq!(s2m.entities.iter().filter(|e| e.name == "a").count(), 1);

        let a2_inc = "struct S {\n    int a\n#include \"field.h\"\n    ;\n};\n";
        let s2i = extract(StructureLanguage::C, a2_inc);
        assert_eq!(s2i.relations.iter().filter(|r| r.target == "field.h").count(), 1);

        let a2_cpp = "struct Config {\n    int a\n#ifdef __cplusplus\n    , b\n#endif\n    ;\n};\n";
        let s2c = extract(StructureLanguage::C, a2_cpp);
        assert!(s2c.entities.iter().any(|e| e.kind == EntityKind::Field && e.name == "a"));
        assert!(!s2c.entities.iter().any(|e| e.name == "b"));

        // A3: contextual C++20 `module`/`import` variables and typedefs do not fail or misclassify.
        let a3 = r"
struct module {};
struct import {};
module arr[4];
typedef module mod_t;
typedef import imp_t;
";
        let s3 = extract(StructureLanguage::Cpp, a3);
        assert!(s3.entities.iter().any(|e| e.kind == EntityKind::TypeAlias && e.name == "mod_t"));
        assert!(s3.entities.iter().any(|e| e.kind == EntityKind::TypeAlias && e.name == "imp_t"));
        assert!(!s3.entities.iter().any(|e| e.kind == EntityKind::Namespace));
        assert_eq!(s3.relations.len(), 0);

        // A4 #2 & #3: negated compound `__cplusplus` in C stays live; dead `#ifndef __cplusplus` in C++ skipped.
        let a4_c = "#if !(defined(FOO) && defined(__cplusplus))\nint live_c_fn(void) { return 1; }\n#endif\n";
        let s4c = extract(StructureLanguage::C, a4_c);
        assert!(
            s4c.entities.iter().any(|e| e.kind == EntityKind::Function && e.name == "live_c_fn")
        );

        let a4_cpp = "#ifndef __cplusplus\nstruct Foo {\n#else\nclass Foo : public Base {\npublic:\n#endif\n    int x;\n};\n";
        let s4cpp = extract(StructureLanguage::Cpp, a4_cpp);
        let f_idx = s4cpp
            .entities
            .iter()
            .position(|e| e.kind == EntityKind::Class && e.name == "Foo")
            .expect("Class Foo");
        assert!(s4cpp.relations.iter().any(|r| {
            r.kind == RelationKind::Inherits && r.source == Some(f_idx) && r.target == "Base"
        }));

        // A5: C-dialect keyword gating (`enum class { A, B }`, `struct Node final;`, C prototypes).
        let a5_c = r"
enum class { A = 1, B = 2 };
struct Node { int v; };
struct S { struct Node final; int y; };
extern const struct Node final;
typedef int MyType;
MyType class(int x);
MyType friend(int x);
MyType namespace(void);
";
        let s5c = extract(StructureLanguage::C, a5_c);
        let ec_idx = s5c
            .entities
            .iter()
            .position(|e| e.kind == EntityKind::Enum && e.name == "class")
            .expect("Enum class");
        assert!(s5c.entities.iter().any(|e| e.name == "A" && e.parent == Some(ec_idx)));
        let s_idx = s5c.entities.iter().position(|e| e.name == "S").expect("S");
        assert!(
            s5c.entities.iter().any(|e| e.kind == EntityKind::Field
                && e.name == "final"
                && e.parent == Some(s_idx))
        );
        assert!(s5c.entities.iter().any(|e| e.kind == EntityKind::Constant && e.name == "final"));
        for fn_name in ["class", "friend", "namespace"] {
            assert!(
                s5c.entities.iter().any(|e| e.kind == EntityKind::Function && e.name == fn_name),
                "missing C prototype {fn_name}"
            );
        }

        // A6: `#if 0 ... #elif <sym> ... #else ... #endif` preserves `#else` and skips C++ `#elifdef`.
        let a6 = r"
#if 0
int dead(void);
#elif defined(_WIN32)
int win_fn(void);
#else
int unix_fn(void);
#endif
#if 0
int dead2(void);
#elifdef __cplusplus
namespace cpp_only { void f(); }
#else
int live_c(void);
#endif
";
        let s6 = extract(StructureLanguage::C, a6);
        let names: Vec<&str> = s6.entities.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, vec!["win_fn", "unix_fn", "live_c"]);

        // A7 & A10: deducing `this`, templated out-of-line ctor, unnamed typedef bitfield,
        // mutable vs const fn-ptr, two-line ALL_CAPS prototype, and RHS `=` inside `<`.
        let a7_cpp = r"
struct S {
    void bar(this S& self, int x);
};
template <typename T> struct Foo { Foo(); };
template <> Foo<ns::Bar>::Foo() {}
const int x = a < b, y = c > (d);
";
        let s7cpp = extract(StructureLanguage::Cpp, a7_cpp);
        assert!(s7cpp.entities.iter().any(|e| e.kind == EntityKind::Method && e.name == "bar"));
        assert!(
            s7cpp
                .entities
                .iter()
                .any(|e| e.kind == EntityKind::Constructor && e.name == "Foo<ns::Bar>::Foo")
        );
        assert!(s7cpp.entities.iter().any(|e| e.kind == EntityKind::Constant && e.name == "x"));
        assert!(s7cpp.entities.iter().any(|e| e.kind == EntityKind::Constant && e.name == "y"));

        let a7_c = r"
typedef unsigned int uint32_t;
struct Reg {
    uint32_t : 4;
    uint32_t bits : 4;
};
const int (*mut_fp)(int) = 0;
int (*const const_fp)(int) = 0;
typedef int BOOL;
BOOL
GET_FLAG(void);
";
        let s7c = extract(StructureLanguage::C, a7_c);
        let reg_idx = s7c.entities.iter().position(|e| e.name == "Reg").expect("Reg");
        let reg_fields: Vec<&str> = s7c
            .entities
            .iter()
            .filter(|e| e.kind == EntityKind::Field && e.parent == Some(reg_idx))
            .map(|e| e.name.as_str())
            .collect();
        assert_eq!(reg_fields, vec!["bits"]);
        assert!(!s7c.entities.iter().any(|e| e.name == "mut_fp"));
        assert!(
            s7c.entities.iter().any(|e| e.kind == EntityKind::Constant && e.name == "const_fp")
        );
        assert!(
            s7c.entities.iter().any(|e| e.kind == EntityKind::Function && e.name == "GET_FLAG")
        );
    }

    #[test]
    fn review_b_split_close_anon_records_knr_inline_tails_macros_and_edge_cases() {
        // B1: split `#ifdef` closing braces in namespace and function body.
        let b1_ns = r"
namespace outer {
struct S {
    int a;
#ifdef FOO
    int b;
};
#else
    int c;
};
#endif
void sibling_in_outer();
}
";
        let sb1 = extract(StructureLanguage::Cpp, b1_ns);
        let outer_idx = sb1.entities.iter().position(|e| e.name == "outer").expect("outer");
        assert!(sb1.entities.iter().any(|e| {
            e.kind == EntityKind::Function
                && e.name == "sibling_in_outer"
                && e.parent == Some(outer_idx)
        }));

        let b1_fn = r"
class Box {
public:
    int get(int x) {
#ifdef FAST
        return x;
    }
#else
        const int fallback = 0;
        return fallback;
    }
#endif
    void real_method();
};
";
        let fn_split = extract(StructureLanguage::Cpp, b1_fn);
        let box_idx = fn_split.entities.iter().position(|e| e.name == "Box").expect("Box");
        assert!(!fn_split.entities.iter().any(|e| e.name == "fallback"));
        assert!(fn_split.entities.iter().any(|e| {
            e.kind == EntityKind::Method && e.name == "real_method" && e.parent == Some(box_idx)
        }));

        // B2: anonymous file/namespace records do not leak orphan fields; attributed C11 promoted fields kept.
        let b2_c = r"
static const struct { int a; int b; } CONFIG = { 1, 2 };
struct { int x; int y; } global_state;
struct Packet {
    union {
        unsigned raw;
        struct { unsigned short lo; unsigned short hi; } __attribute__((packed));
    };
};
";
        let sb2 = extract(StructureLanguage::C, b2_c);
        assert!(!sb2.entities.iter().any(|e| e.kind == EntityKind::Field && e.parent.is_none()));
        assert!(sb2.entities.iter().any(|e| e.kind == EntityKind::Constant && e.name == "CONFIG"));
        let pkt_idx = sb2.entities.iter().position(|e| e.name == "Packet").expect("Packet");
        let pkt_fields: Vec<&str> = sb2
            .entities
            .iter()
            .filter(|e| e.kind == EntityKind::Field && e.parent == Some(pkt_idx))
            .map(|e| e.name.as_str())
            .collect();
        assert_eq!(pkt_fields, vec!["raw", "lo", "hi"]);

        // B3: K&R C function definitions extracted accurately.
        let b3 = r"
int foo(a, b)
int a;
int b;
{
    return a + b;
}
int add(x, y)
int x, y;
{ return x + y; }
int after(void) { return 0; }
";
        let sb3 = extract(StructureLanguage::C, b3);
        let fns: Vec<&str> = sb3
            .entities
            .iter()
            .filter(|e| e.kind == EntityKind::Function)
            .map(|e| e.name.as_str())
            .collect();
        assert_eq!(fns, vec!["foo", "add", "after"]);

        // B4: inline record tails inside classes & full `DeclSpecs` preservation.
        let b4_cpp = r"
struct Outer {
    struct Inner { int x; } make_inner() { return {1}; }
    int real_field;
    static const struct Inner2 { int y; } kVal;
};
";
        let sb4 = extract(StructureLanguage::Cpp, b4_cpp);
        let outer_idx = sb4.entities.iter().position(|e| e.name == "Outer").expect("Outer");
        assert!(sb4.entities.iter().any(|e| {
            e.kind == EntityKind::Method && e.name == "make_inner" && e.parent == Some(outer_idx)
        }));
        assert!(sb4.entities.iter().any(|e| {
            e.kind == EntityKind::Field && e.name == "real_field" && e.parent == Some(outer_idx)
        }));
        let kval = sb4.entities.iter().find(|e| e.name == "kVal").expect("kVal");
        assert_eq!(kval.kind, EntityKind::Constant);
        assert!(kval.modifiers.iter().any(|m| m == "static"));
        assert!(kval.modifiers.iter().any(|m| m == "const"));

        let b4_c = "static inline struct Ret { int x; } make_ret(void) { struct Ret r = {1}; return r; }\n";
        let ret_c = extract(StructureLanguage::C, b4_c);
        let mr = ret_c.entities.iter().find(|e| e.name == "make_ret").expect("make_ret");
        assert!(mr.modifiers.iter().any(|m| m == "static"));
        assert!(mr.modifiers.iter().any(|m| m == "inline"));

        // B6: typedef return types before `#ifdef` and `ALL_CAPS` typedefs in records.
        let b6_c = r"
typedef int my_ret_t;
my_ret_t
#ifdef EXTRA_ATTR
__attribute__((unused))
#endif
make_thing(int x);
";
        let ifdef_ret = extract(StructureLanguage::C, b6_c);
        assert!(
            ifdef_ret
                .entities
                .iter()
                .any(|e| e.kind == EntityKind::Function && e.name == "make_thing")
        );

        let b6_cpp = r"
typedef void *HANDLE;
struct WinCtx {
    HANDLE
    get_handle(void);
    HANDLE
    event_handle;
};
";
        let win_ctx = extract(StructureLanguage::Cpp, b6_cpp);
        assert!(
            win_ctx.entities.iter().any(|e| e.kind == EntityKind::Method && e.name == "get_handle")
        );
        let eh = win_ctx.entities.iter().find(|e| e.name == "event_handle").expect("event_handle");
        assert!(b6_cpp[eh.byte_span.start..eh.byte_span.end].starts_with("HANDLE"));

        // B7, B8, B9: calling-convention fn-ptr attrs, out-of-line fn returning fn-ptr,
        // `[[attr]]` before `(`, class-body macros, and `operator ::ns::T`.
        let b7_c = r"
struct VTable {
    void (__attribute__((cdecl)) *cb)(int);
    void (__declspec(dllimport) *win_cb)(int);
    int ok;
};
void (__attribute__((cdecl)) *global_cb)(int);
";
        let vtable = extract(StructureLanguage::C, b7_c);
        assert!(
            !vtable.entities.iter().any(|e| e.name == "__attribute__" || e.name == "__declspec")
        );
        let vt_idx = vtable.entities.iter().position(|e| e.name == "VTable").expect("VTable");
        let vt_fields: Vec<&str> = vtable
            .entities
            .iter()
            .filter(|e| e.kind == EntityKind::Field && e.parent == Some(vt_idx))
            .map(|e| e.name.as_str())
            .collect();
        assert_eq!(vt_fields, vec!["cb", "win_cb", "ok"]);

        let b789_cpp = r"
struct Foo {
    void (*get_handler(int x))(int);
    int get [[nodiscard]] () const;
    DISALLOW_COPY_AND_ASSIGN(Foo);
    FRIEND_TEST(FooTest, Basic);
    Q_DISABLE_COPY(Foo);
    operator ::ns::T() const;
    operator const ::ns::T&() const;
    int real_field;
};
void (*Foo::get_handler(int x))(int) { return 0; }
int foo [[nodiscard]] (int x) { return x; }
";
        let op_res = extract(StructureLanguage::Cpp, b789_cpp);
        assert!(op_res.entities.iter().any(|e| {
            e.kind == EntityKind::Method
                && e.name == "Foo::get_handler"
                && e.modifiers.iter().any(|m| m == "out_of_line")
        }));
        assert!(op_res.entities.iter().any(|e| e.kind == EntityKind::Function && e.name == "foo"));
        assert!(op_res.entities.iter().any(|e| e.kind == EntityKind::Method && e.name == "get"));
        assert!(!op_res.entities.iter().any(|e| {
            matches!(e.name.as_str(), "DISALLOW_COPY_AND_ASSIGN" | "FRIEND_TEST" | "Q_DISABLE_COPY")
        }));
        assert!(
            op_res
                .entities
                .iter()
                .any(|e| e.kind == EntityKind::Method && e.name == "operator ::ns::T")
        );
        assert!(
            op_res
                .entities
                .iter()
                .any(|e| e.kind == EntityKind::Method && e.name == "operator const ::ns::T&")
        );

        // B10: preproc inside `skip_function_body`, `parse_enum_step`, and `parse_typedef_declarators`.
        let b10_c = r#"
static inline int helper(void) {
#ifdef __cplusplus
#include <cpp_only>
#define CPP_MACRO 1
#endif
    return 0;
}
enum Flags {
    FLAG_A = BASE_FLAG
#ifdef EXTRA
    | EXTRA_FLAG
#endif
    ,
    FLAG_B = (
#include "val.h"
        1)
};
typedef int
#ifndef __cplusplus
c_only_t
#else
cpp_only_t
#endif
;
"#;
        let preproc = extract(StructureLanguage::C, b10_c);
        assert!(!preproc.entities.iter().any(|e| e.name == "CPP_MACRO" || e.name == "EXTRA_FLAG"));
        assert!(!preproc.relations.iter().any(|r| r.target == "<cpp_only>"));
        assert!(preproc.relations.iter().any(|r| r.target == "val.h"));
        assert!(
            preproc
                .entities
                .iter()
                .any(|e| e.kind == EntityKind::TypeAlias && e.name == "c_only_t")
        );
        assert!(!preproc.entities.iter().any(|e| e.name == "cpp_only_t"));

        // B11 & B13: `struct ALL_CAPS var{1};`, `enum API_EXPORT E`, parenthesized declarators,
        // and comment-free template/base/import reconstruction.
        let b11_cpp = r#"
import </*c*/ string>;
struct MY_TYPE { int x; };
struct Outer { struct MY_TYPE var{1}; };
struct MY_TYPE global_var{2};
enum API_EXPORT Status { OK = 0, ERR = 1 };
enum FMT_SO_VISIBILITY("default") Color { RED = 1, BLUE = 2 };
template <typename T> struct Box {};
template <> struct Box</*c*/ int> : public Base<int, /*d*/ double> {};
"#;
        let edge_cpp = extract(StructureLanguage::Cpp, b11_cpp);
        assert!(!edge_cpp.entities.iter().any(|e| e.kind == EntityKind::Struct && e.name == "var"));
        assert!(
            !edge_cpp
                .entities
                .iter()
                .any(|e| e.kind == EntityKind::Struct && e.name == "global_var")
        );
        assert!(edge_cpp.entities.iter().any(|e| e.kind == EntityKind::Field && e.name == "var"));
        assert!(edge_cpp.entities.iter().any(|e| e.kind == EntityKind::Enum && e.name == "Status"));
        assert!(edge_cpp.entities.iter().any(|e| e.kind == EntityKind::Enum && e.name == "Color"));
        assert!(
            edge_cpp.entities.iter().any(|e| e.kind == EntityKind::Struct && e.name == "Box<int>")
        );
        assert!(edge_cpp.relations.iter().any(|r| r.target == "Base<int, double>"));
        assert!(edge_cpp.relations.iter().any(|r| r.target == "<string>"));

        let b11_c = "typedef int (fn_t)(int);\ntypedef int (arr_t)[4];\nstruct S { int (x); int (arr)[4]; };\n";
        let paren_c = extract(StructureLanguage::C, b11_c);
        assert!(
            paren_c.entities.iter().any(|e| e.kind == EntityKind::TypeAlias && e.name == "fn_t")
        );
        assert!(
            paren_c.entities.iter().any(|e| e.kind == EntityKind::TypeAlias && e.name == "arr_t")
        );
        assert!(paren_c.entities.iter().any(|e| e.kind == EntityKind::Field && e.name == "x"));
        assert!(paren_c.entities.iter().any(|e| e.kind == EntityKind::Field && e.name == "arr"));
    }

    #[test]
    fn review_c_and_d_linear_scaling_and_nesting_bounds() {
        use std::fmt::Write as _;

        // C1: repeated `__attribute__((a))` and `MACRO(0)` before trailing declarator stay O(N).
        let c1a = format!("typedef int x {} y;\n", "__attribute__((a)) ".repeat(4_000));
        let attr_res = extract(StructureLanguage::C, &c1a);
        assert!(attr_res.entities.iter().any(|e| e.kind == EntityKind::TypeAlias && e.name == "y"));

        let c1b = format!("struct S {{ int x {} y; }};\n", "MACRO(0) ".repeat(4_000));
        let macro_res = extract(StructureLanguage::C, &c1b);
        assert!(macro_res.entities.iter().any(|e| e.kind == EntityKind::Field && e.name == "y"));

        // C2: long C++17 `namespace a::b::...` chain is capped cleanly at `MAX_NESTING_DEPTH`.
        let c2 = format!("namespace {} {{}}\n", vec!["a"; 400].join("::"));
        let out_c2 = CCppExtractor.extract(
            StructureLanguage::Cpp,
            c2.as_bytes(),
            &ExtractionLimits::default(),
        );
        assert!(matches!(out_c2, FileOutcome::Capped(_)), "got {out_c2:?}");

        // C3: multi-declarator direct-init variables stay O(N).
        let c3 = format!(
            "int {};\n",
            (0..4_000).map(|i| format!("x{i}(0)")).collect::<Vec<_>>().join(", ")
        );
        let sc3 = extract(StructureLanguage::Cpp, &c3);
        assert_eq!(sc3.entities.len(), 0);

        // C4a: repeated `\'` inside `#define` stays O(N).
        let c4 = format!("#define X {}\nint ok(void);\n", "\\'".repeat(16_384));
        let sc4 = extract(StructureLanguage::C, &c4);
        assert!(sc4.entities.iter().any(|e| e.kind == EntityKind::Function && e.name == "ok"));

        // D1: 5,000 `#include`s followed by 20,000 empty anonymous `typedef enum{};` stays O(N).
        let mut d1 = String::new();
        for i in 0..5_000 {
            let _ = writeln!(d1, "#include \"h{i}.h\"");
        }
        for _ in 0..20_000 {
            d1.push_str("typedef enum{};\n");
        }
        let sd1 = extract(StructureLanguage::C, &d1);
        assert_eq!(sd1.relations.len(), 5_000);
        assert_eq!(sd1.entities.len(), 0);

        // D3: heterogeneous deep nesting, deep angles, and deep `#ifdef` are all capped at 256.
        for (lang, capped_src) in [
            (StructureLanguage::C, format!("void f({}{});\n", "[".repeat(400), "]".repeat(400))),
            (StructureLanguage::C, format!("void f({}{});\n", "{".repeat(400), "}".repeat(400))),
            (StructureLanguage::Cpp, format!("int a{{{}{}}};\n", "(".repeat(400), ")".repeat(400))),
            (
                StructureLanguage::Cpp,
                format!("typedef {}int{} T;\n", "A<".repeat(400), ">".repeat(400)),
            ),
            (
                StructureLanguage::C,
                format!("{}int ok(void);\n{}", "#ifdef A\n".repeat(400), "#endif\n".repeat(400)),
            ),
        ] {
            let outcome =
                CCppExtractor.extract(lang, capped_src.as_bytes(), &ExtractionLimits::default());
            assert!(matches!(outcome, FileOutcome::Capped(_)), "expected Capped, got {outcome:?}");
        }
    }

    #[test]
    fn consecutive_semicolonless_macros_and_struct_field_macros_preserve_declarations_and_spans() {
        let cpp_eof = "\
namespace ns {
void println();
}
FMT_PRAGMA_GCC(pop_options)
FMT_PRAGMA_MSVC(warning(pop))
FMT_END_EXPORT
FMT_END_NAMESPACE
";
        let s_cpp = extract(StructureLanguage::Cpp, cpp_eof);
        assert!(
            s_cpp.entities.iter().any(|e| e.kind == EntityKind::Function && e.name == "println")
        );

        let c_macros = "\
ZSTD_FOR_EACH(A, B)
ZSTD_FOR_EACH(C, D)
typedef enum { search_hashChain = 0, search_binaryTree = 1 } searchMethod_e;
WRAP_BINARY(proxy_matmul, PyNumber_MatrixMultiply)
WRAP_BINARY(proxy_imatmul, PyNumber_InPlaceMatrixMultiply)
static int proxy_bool(void *p) { return p != 0; }
typedef struct {
    PyObject_HEAD
    _Py_COMMON_FIELDS(func_)
    void *func_doc;
} PyFuncObject;
";
        let s_c = extract(StructureLanguage::C, c_macros);
        assert!(
            s_c.entities.iter().any(|e| e.kind == EntityKind::Enum && e.name == "searchMethod_e")
        );
        assert!(
            s_c.entities.iter().any(|e| e.kind == EntityKind::Function && e.name == "proxy_bool")
        );
        let doc = s_c
            .entities
            .iter()
            .find(|e| e.kind == EntityKind::Field && e.name == "func_doc")
            .expect("func_doc field");
        assert_eq!(doc.line_span.start, 10);
    }
}
