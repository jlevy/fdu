//! Non-rewinding C/C++ declarator, callable, typedef, and const-binding analysis.
//!
//! Operates on slices of active (non-preprocessor, non-skipped) token indices into
//! `CParser::tokens` collected in a single forward pass—eliminating speculative rewinds,
//! double-emitted preprocessor directives, and `O(N^2)` lookahead loops.

use std::borrow::Cow;

use super::{
    ByteSpan, CParser, DeclSpecs, DepthTracker, EntityKind, FileOutcome, MAX_NESTING_DEPTH,
    StructureEntity, Token, TokenKind, hash_name, is_c_keyword, is_dialect_keyword,
    is_macro_like_ident, nesting_cap_err, push_unique, token_text,
};

struct DeclItem {
    active_start: usize,
    name_end: usize,
    active_end: usize,
    parens_start: usize,
    parens_end: usize,
    had_colon: bool,
    saw_eq: bool,
}

#[derive(Default)]
struct ItemAcc {
    start: usize,
    name_end: Option<usize>,
    parens_start: usize,
    had_colon: bool,
    saw_eq: bool,
    in_init: bool,
}

impl ItemAcc {
    fn flush(&mut self, items: &mut Vec<DeclItem>, active_len: usize, parens_len: usize) {
        items.push(DeclItem {
            active_start: self.start,
            name_end: self.name_end.unwrap_or(active_len),
            active_end: active_len,
            parens_start: self.parens_start,
            parens_end: parens_len,
            had_colon: self.had_colon,
            saw_eq: self.saw_eq,
        });
        *self = Self { start: active_len, parens_start: parens_len, ..Self::default() };
    }
}

struct FnPtrReturnName {
    name: String,
    span: ByteSpan,
    inner_params: Option<(usize, usize)>,
}

struct CallableInfo {
    kind: EntityKind,
    name: String,
    name_span: ByteSpan,
    modifiers: Vec<String>,
}

impl CParser<'_> {
    /// Parse a C or C++ declarator statement in a single non-rewinding forward pass.
    pub(super) fn parse_declarator_statement(
        &mut self,
        decl_start: usize,
        specs: DeclSpecs,
    ) -> Result<(), FileOutcome> {
        let in_rec = self.in_record();
        let mut active: Vec<usize> = Vec::new();
        let mut top_parens: Vec<(usize, usize)> = Vec::new();
        let mut items: Vec<DeclItem> = Vec::new();
        let mut cur = ItemAcc::default();
        let mut tracker = DepthTracker::default();
        let mut next_rangle_pos = 0usize;
        let mut saw_function_try = false;
        let mut header_end_override: Option<usize> = None;
        let mut term: Option<TokenKind> = None;

        while let Some(tok) = self.peek() {
            let kind = tok.kind();
            if kind.is_preproc() {
                if active.is_empty() && items.is_empty() && !cur.in_init {
                    return Ok(());
                }
                self.try_handle_preproc(tok)?;
                continue;
            }

            if tracker.at_top() {
                if cur.in_init {
                    match kind {
                        TokenKind::Comma => {
                            cur.flush(&mut items, active.len(), top_parens.len());
                            self.pos += 1;
                            continue;
                        }
                        TokenKind::Semi | TokenKind::RBrace => {
                            cur.flush(&mut items, active.len(), top_parens.len());
                            term = Some(kind);
                            break;
                        }
                        _ => {}
                    }
                } else {
                    match kind {
                        TokenKind::Eq => {
                            if self.prev_is_operator_kw() {
                                active.push(self.pos);
                                self.pos += 1;
                                continue;
                            }
                            if specs.has(DeclSpecs::FRIEND) {
                                let _ = self.skip_to_semi()?;
                                return Ok(());
                            }
                            if items.is_empty()
                                && !top_parens.is_empty()
                                && self.is_eq_callable_rhs()
                            {
                                let h_end = header_end_override.unwrap_or(active.len());
                                if let Some(fn_info) = self.classify_callable_header(
                                    &active,
                                    (0, h_end),
                                    &top_parens,
                                    Some(TokenKind::Eq),
                                    in_rec,
                                    false,
                                    specs,
                                ) {
                                    return self.finish_eq_callable(decl_start, fn_info);
                                }
                            }
                            cur.name_end = Some(active.len());
                            cur.saw_eq = true;
                            cur.in_init = true;
                            self.pos += 1;
                            continue;
                        }
                        TokenKind::LBrace => {
                            if items.is_empty() && !cur.saw_eq {
                                let h_end = header_end_override.unwrap_or(active.len());
                                if let Some(fn_info) = self.classify_callable_header(
                                    &active,
                                    (0, h_end),
                                    &top_parens,
                                    Some(TokenKind::LBrace),
                                    in_rec,
                                    false,
                                    specs,
                                ) {
                                    return self.finish_brace_callable(
                                        decl_start,
                                        fn_info,
                                        saw_function_try,
                                    );
                                }
                            }
                            let _ = self.skip_function_body()?;
                            if self.peek().is_some_and(|t| {
                                matches!(t.kind(), TokenKind::Semi | TokenKind::Comma)
                            }) {
                                cur.name_end = Some(active.len());
                                cur.in_init = true;
                                continue;
                            }
                            return Ok(());
                        }
                        TokenKind::Semi => {
                            if specs.has(DeclSpecs::FRIEND) {
                                self.pos += 1;
                                return Ok(());
                            }
                            // K&R C function definition: `int foo(a, b) int a; int b; { ... }`
                            // or `int add(x, y) int x, y; { ... }`. Strictly gated on C mode,
                            // `p_after < active.len()`, all commas after `)`, and non-keyword params.
                            if !self.is_cpp()
                                && !in_rec
                                && !top_parens.is_empty()
                                && (items.is_empty() || items[0].parens_end == top_parens.len())
                            {
                                let (_, p_after) = top_parens[top_parens.len() - 1];
                                if p_after < active.len()
                                    && self.looks_like_knr_params(&active, &top_parens)
                                {
                                    let save_pos = self.pos;
                                    if self.try_skip_knr_decls_to_brace()? {
                                        if let Some(fn_info) = self.classify_callable_header(
                                            &active,
                                            (0, p_after),
                                            &top_parens,
                                            Some(TokenKind::LBrace),
                                            false,
                                            true,
                                            specs,
                                        ) {
                                            return self
                                                .finish_brace_callable(decl_start, fn_info, false);
                                        }
                                        let _ = self.skip_function_body()?;
                                        return Ok(());
                                    }
                                    self.pos = save_pos;
                                }
                            }
                            cur.flush(&mut items, active.len(), top_parens.len());
                            term = Some(TokenKind::Semi);
                            break;
                        }
                        TokenKind::RBrace => {
                            if active.len() > cur.start {
                                cur.flush(&mut items, active.len(), top_parens.len());
                            }
                            term = Some(TokenKind::RBrace);
                            break;
                        }
                        TokenKind::Comma => {
                            if self.prev_is_operator_kw() {
                                active.push(self.pos);
                                self.pos += 1;
                                continue;
                            }
                            cur.flush(&mut items, active.len(), top_parens.len());
                            self.pos += 1;
                            continue;
                        }
                        TokenKind::LParen => {
                            let Some(pair) = self.collect_balanced_into(
                                TokenKind::LParen,
                                TokenKind::RParen,
                                &mut active,
                            )?
                            else {
                                break;
                            };
                            top_parens.push(pair);
                            continue;
                        }
                        TokenKind::LBracket => {
                            self.collect_balanced_into(
                                TokenKind::LBracket,
                                TokenKind::RBracket,
                                &mut active,
                            )?;
                            continue;
                        }
                        TokenKind::Ident
                            if self.is_cpp()
                                && items.is_empty()
                                && !top_parens.is_empty()
                                && self.text_of(tok).as_ref() == "requires" =>
                        {
                            header_end_override.get_or_insert(active.len());
                            self.skip_requires_clause()?;
                            continue;
                        }
                        TokenKind::Ident
                            if self.is_cpp()
                                && items.is_empty()
                                && !top_parens.is_empty()
                                && self.text_of(tok).as_ref() == "try" =>
                        {
                            saw_function_try = true;
                            header_end_override.get_or_insert(active.len());
                            self.pos += 1;
                            continue;
                        }
                        TokenKind::Colon => {
                            if items.is_empty()
                                && !top_parens.is_empty()
                                && !self.looks_like_bitfield_colon()
                            {
                                header_end_override.get_or_insert(active.len());
                                self.skip_member_init_list()?;
                                continue;
                            }
                            if in_rec {
                                cur.name_end = Some(active.len());
                                cur.had_colon = true;
                                cur.in_init = true;
                            }
                            self.pos += 1;
                            continue;
                        }
                        _ => {}
                    }
                }
            }

            let prev_active_kind = active.last().map(|&idx| self.tokens[idx].kind());
            if !cur.in_init {
                active.push(self.pos);
            }
            match kind {
                TokenKind::LAngle if tracker.delim == 0 => {
                    let opens_angle = if cur.in_init {
                        self.rhs_langle_looks_like_template_args(&mut next_rangle_pos)
                    } else {
                        !self.prev_is_operator_kw()
                            && matches!(
                                prev_active_kind,
                                Some(TokenKind::Ident | TokenKind::RAngle | TokenKind::RShift)
                            )
                    };
                    if opens_angle {
                        tracker.step_angle(kind)?;
                    }
                }
                TokenKind::RAngle | TokenKind::RShift
                    if tracker.delim == 0 && tracker.angle > 0 =>
                {
                    tracker.step_angle(kind)?;
                }
                TokenKind::LParen
                | TokenKind::LBracket
                | TokenKind::LBrace
                | TokenKind::RParen
                | TokenKind::RBracket
                | TokenKind::RBrace => {
                    tracker.step_delim(kind, self.scopes.len())?;
                }
                _ => {}
            }
            self.pos += 1;
        }

        if term.is_none() && self.peek().is_none() && (!active.is_empty() || !items.is_empty()) {
            return Err(FileOutcome::ParseError(
                "unterminated declaration at end of file".to_owned(),
            ));
        }
        if specs.has(DeclSpecs::FRIEND) {
            if term == Some(TokenKind::Semi) {
                self.pos += 1;
            } else {
                self.skip_statement_or_block(false)?;
            }
            return Ok(());
        }
        if term == Some(TokenKind::Semi) {
            return self.finish_semi_statement(
                decl_start,
                specs,
                &active,
                &top_parens,
                &items,
                header_end_override,
                in_rec,
            );
        }
        if term == Some(TokenKind::RBrace) && !items.is_empty() {
            let end_byte = self.peek().map_or(decl_start, |t| t.span().start);
            self.emit_data_items(decl_start, end_byte, specs, &active, &items, in_rec)?;
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn finish_semi_statement(
        &mut self,
        decl_start: usize,
        specs: DeclSpecs,
        active: &[usize],
        top_parens: &[(usize, usize)],
        items: &[DeclItem],
        header_end_override: Option<usize>,
        in_rec: bool,
    ) -> Result<(), FileOutcome> {
        let semi_end = self.peek().map_or(decl_start, |t| t.span().end);

        if items.len() == 1 && !items[0].saw_eq && !items[0].had_colon && !top_parens.is_empty() {
            let h_end = header_end_override.unwrap_or(items[0].active_end);
            if let Some(mut fn_info) = self.classify_callable_header(
                active,
                (0, h_end),
                top_parens,
                Some(TokenKind::Semi),
                in_rec,
                false,
                specs,
            ) {
                self.pos += 1;
                push_unique(&mut fn_info.modifiers, "prototype");
                return self.emit_callable_entity(decl_start, semi_end, fn_info);
            }
        }

        // Multi-declarator prototype statement with O(1) paren slicing per item (fixes `#528` C3).
        if items.len() > 1 && !top_parens.is_empty() {
            let mut any_callable = false;
            let mut classified: Vec<Option<CallableInfo>> = Vec::with_capacity(items.len());
            for (item_idx, item) in items.iter().enumerate() {
                if item.saw_eq || item.had_colon || item.parens_start == item.parens_end {
                    classified.push(None);
                    continue;
                }
                let mut slice_specs = specs;
                if item_idx > 0 {
                    slice_specs.set(DeclSpecs::INLINE_TYPE_PREFIX);
                }
                let info = self.classify_callable_header(
                    active,
                    (item.active_start, item.active_end),
                    &top_parens[item.parens_start..item.parens_end],
                    Some(TokenKind::Semi),
                    in_rec,
                    false,
                    slice_specs,
                );
                any_callable |= info.is_some();
                classified.push(info);
            }
            if any_callable {
                self.pos += 1;
                let parent = self.current_parent();
                let shared_type_const = specs.has_const_qualifier()
                    || self.type_prefix_has_top_level_const(
                        &active[items[0].active_start..items[0].name_end],
                    );
                let base_mods = collect_data_modifiers_without_const(
                    specs,
                    if in_rec { self.enclosing_record_access() } else { None },
                );
                for (item_idx, (item, info)) in items.iter().zip(classified).enumerate() {
                    if let Some(mut fn_info) = info {
                        push_unique(&mut fn_info.modifiers, "prototype");
                        self.emit_callable_entity(decl_start, semi_end, fn_info)?;
                    } else if in_rec {
                        self.emit_single_data_item(
                            decl_start,
                            semi_end,
                            parent,
                            specs,
                            &base_mods,
                            shared_type_const,
                            &active[item.active_start..item.name_end],
                            item_idx,
                            item.had_colon,
                            true,
                        )?;
                    }
                }
                return Ok(());
            }
        }

        // Skip standalone semicolon-terminated macro invocations (file/namespace scope and
        // macro-like class-body invocations like `DISALLOW_COPY_AND_ASSIGN(Widget);`, `#528` B8).
        if !specs.any()
            && items.len() == 1
            && !items[0].saw_eq
            && !items[0].had_colon
            && is_macro_invocation_only(0, items[0].active_end, top_parens)
            && (!in_rec || is_macro_like_ident(self.text_of(self.tokens[active[0]]).as_ref()))
        {
            self.pos += 1;
            return Ok(());
        }

        self.pos += 1;
        self.emit_data_items(decl_start, semi_end, specs, active, items, in_rec)
    }

    fn emit_callable_entity(
        &mut self,
        decl_start: usize,
        end_byte: usize,
        fn_info: CallableInfo,
    ) -> Result<(), FileOutcome> {
        let span = ByteSpan::new(decl_start, end_byte);
        let parent = self.current_parent();
        self.push_entity(StructureEntity {
            kind: fn_info.kind,
            name: fn_info.name,
            parent,
            byte_span: span,
            name_span: fn_info.name_span,
            line_span: self.line_idx.line_span(span),
            modifiers: fn_info.modifiers,
        })?;
        Ok(())
    }

    fn is_eq_callable_rhs(&self) -> bool {
        let Some(next) = self.peek_at(1) else {
            return false;
        };
        (next.kind() == TokenKind::Number && self.text_of(next).as_ref() == "0")
            || (next.kind() == TokenKind::Ident
                && matches!(self.text_of(next).as_ref(), "default" | "delete"))
    }

    fn finish_eq_callable(
        &mut self,
        decl_start: usize,
        mut fn_info: CallableInfo,
    ) -> Result<(), FileOutcome> {
        self.pos += 1; // consume `=`
        let eq_mod = self.peek().and_then(|t| match t.kind() {
            TokenKind::Number if self.text_of(t).as_ref() == "0" => Some("pure_virtual"),
            TokenKind::Ident if self.text_of(t).as_ref() == "default" => Some("default"),
            TokenKind::Ident if self.text_of(t).as_ref() == "delete" => Some("delete"),
            _ => None,
        });
        let Some(end_byte) = self.skip_to_semi()? else {
            return Err(FileOutcome::ParseError(
                "unterminated defaulted/deleted function declaration at end of file".to_owned(),
            ));
        };
        if let Some(m) = eq_mod {
            push_unique(&mut fn_info.modifiers, m);
        }
        self.emit_callable_entity(decl_start, end_byte, fn_info)
    }

    fn finish_brace_callable(
        &mut self,
        decl_start: usize,
        fn_info: CallableInfo,
        saw_function_try: bool,
    ) -> Result<(), FileOutcome> {
        let mut body_end = self.skip_function_body()?;
        if saw_function_try
            || (self.is_cpp() && self.peek().is_some_and(|t| self.is_ident(t, "catch")))
        {
            while self.peek().is_some_and(|t| self.is_ident(t, "catch")) {
                self.pos += 1;
                if self.peek().is_some_and(|t| t.kind() == TokenKind::LParen) {
                    self.skip_balanced(TokenKind::LParen, TokenKind::RParen)?;
                }
                if self.peek().is_some_and(|t| t.kind() == TokenKind::LBrace) {
                    body_end = self.skip_function_body()?;
                } else {
                    return Err(FileOutcome::ParseError(
                        "unterminated catch handler at end of file".to_owned(),
                    ));
                }
            }
        }
        self.emit_callable_entity(decl_start, body_end, fn_info)
    }

    fn emit_data_items(
        &mut self,
        decl_start: usize,
        end_byte: usize,
        specs: DeclSpecs,
        active: &[usize],
        items: &[DeclItem],
        in_rec: bool,
    ) -> Result<(), FileOutcome> {
        if items.is_empty() {
            return Ok(());
        }
        let parent = self.current_parent();
        let base_mods = collect_data_modifiers_without_const(
            specs,
            if in_rec { self.enclosing_record_access() } else { None },
        );
        let shared_type_const = specs.has_const_qualifier()
            || self
                .type_prefix_has_top_level_const(&active[items[0].active_start..items[0].name_end]);
        for (item_idx, item) in items.iter().enumerate() {
            self.emit_single_data_item(
                decl_start,
                end_byte,
                parent,
                specs,
                &base_mods,
                shared_type_const,
                &active[item.active_start..item.name_end],
                item_idx,
                item.had_colon,
                in_rec,
            )?;
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn emit_single_data_item(
        &mut self,
        decl_start: usize,
        end_byte: usize,
        parent: Option<usize>,
        specs: DeclSpecs,
        base_mods: &[String],
        shared_type_const: bool,
        name_slice: &[usize],
        item_idx: usize,
        had_colon: bool,
        in_rec: bool,
    ) -> Result<(), FileOutcome> {
        if item_idx == 0
            && had_colon
            && !specs.has(DeclSpecs::INLINE_TYPE_PREFIX)
            && self.is_unnamed_bitfield_type_only(name_slice)
        {
            return Ok(());
        }
        let Some((name, name_span)) = self.extract_declarator_name(name_slice) else {
            return Ok(());
        };
        if is_dialect_keyword(&name, self.is_cpp()) {
            return Ok(());
        }
        let is_const_binding =
            self.declarator_is_const_binding(specs, shared_type_const, name_slice);
        if !in_rec && !is_const_binding {
            return Ok(());
        }
        let kind = if in_rec && !(specs.has(DeclSpecs::STATIC) && is_const_binding) {
            EntityKind::Field
        } else {
            EntityKind::Constant
        };
        let mut mods = base_mods.to_vec();
        if is_const_binding && !specs.has(DeclSpecs::CONSTEXPR) && !specs.has(DeclSpecs::CONSTINIT)
        {
            push_unique(&mut mods, "const");
        }
        let span = ByteSpan::new(decl_start, end_byte);
        self.push_entity(StructureEntity {
            kind,
            name,
            parent,
            byte_span: span,
            name_span,
            line_span: self.line_idx.line_span(span),
            modifiers: mods,
        })?;
        Ok(())
    }

    fn is_unnamed_bitfield_type_only(&self, slice: &[usize]) -> bool {
        let mut non_cv_groups = 0usize;
        let mut prev_was_scope = false;
        let mut i = 0usize;
        while i < slice.len() {
            let tok = self.tokens[slice[i]];
            match tok.kind() {
                TokenKind::Star | TokenKind::Amp | TokenKind::AmpAmp | TokenKind::LBracket => {
                    return false;
                }
                TokenKind::ColonColon => {
                    prev_was_scope = true;
                    i += 1;
                }
                TokenKind::LAngle => {
                    i = self.skip_angle_in_slice(slice, i);
                    prev_was_scope = false;
                }
                TokenKind::Ident => {
                    let w = self.text_of(tok);
                    if is_bitfield_builtin_type_kw(w.as_ref()) {
                        return false;
                    }
                    if !matches!(w.as_ref(), "const" | "__const" | "volatile" | "typename")
                        && !prev_was_scope
                    {
                        non_cv_groups += 1;
                    }
                    prev_was_scope = false;
                    i += 1;
                }
                _ => {
                    prev_was_scope = false;
                    i += 1;
                }
            }
        }
        non_cv_groups <= 1
    }

    fn rhs_langle_looks_like_template_args(&self, next_rangle_pos: &mut usize) -> bool {
        if self.pos == 0
            || !matches!(
                self.tokens[self.pos - 1].kind(),
                TokenKind::Ident | TokenKind::RAngle | TokenKind::RShift
            )
        {
            return false;
        }
        if *next_rangle_pos <= self.pos {
            let mut k = self.pos + 1;
            while k < self.tokens.len()
                && !matches!(
                    self.tokens[k].kind(),
                    TokenKind::RAngle
                        | TokenKind::RShift
                        | TokenKind::Semi
                        | TokenKind::LBrace
                        | TokenKind::RBrace
                )
            {
                k += 1;
            }
            *next_rangle_pos = k;
        }
        if *next_rangle_pos >= self.tokens.len()
            || !matches!(
                self.tokens[*next_rangle_pos].kind(),
                TokenKind::RAngle | TokenKind::RShift
            )
            || *next_rangle_pos - self.pos > 128
        {
            return false;
        }
        let mut angle = 1usize;
        let mut paren = 0usize;
        let max_idx = (self.pos + 128).min(self.tokens.len());
        let mut j = self.pos + 1;
        while j < max_idx {
            match self.tokens[j].kind() {
                TokenKind::Semi | TokenKind::LBrace | TokenKind::RBrace | TokenKind::Eq
                    if paren == 0 =>
                {
                    return false;
                }
                TokenKind::LParen | TokenKind::LBracket => paren += 1,
                TokenKind::RParen | TokenKind::RBracket => {
                    if paren == 0 {
                        return false;
                    }
                    paren -= 1;
                }
                TokenKind::LAngle if paren == 0 => {
                    if matches!(
                        self.tokens[j - 1].kind(),
                        TokenKind::Ident | TokenKind::RAngle | TokenKind::RShift
                    ) {
                        angle += 1;
                    } else {
                        return false;
                    }
                }
                TokenKind::RAngle if paren == 0 => {
                    angle -= 1;
                    if angle == 0 {
                        return self
                            .tokens
                            .get(j + 1)
                            .is_some_and(|t| is_template_follow(t.kind()));
                    }
                }
                TokenKind::RShift if paren == 0 => {
                    if angle <= 2 {
                        return self
                            .tokens
                            .get(j + 1)
                            .is_some_and(|t| is_template_follow(t.kind()));
                    }
                    angle -= 2;
                }
                _ => {}
            }
            j += 1;
        }
        false
    }

    fn type_prefix_has_top_level_const(&self, slice: &[usize]) -> bool {
        if slice.len() > 3
            && self.tokens[slice[0]].kind() == TokenKind::Ident
            && is_macro_like_ident(self.text_of(self.tokens[slice[0]]).as_ref())
            && self.tokens[slice[1]].kind() == TokenKind::LParen
            && let Some(after) =
                self.find_matching_delim_in_slice(slice, 1, TokenKind::LParen, TokenKind::RParen)
            && after < slice.len()
            && self.declarator_is_const_binding(DeclSpecs::default(), false, &slice[2..after - 1])
        {
            return true;
        }
        let (mut depth, mut angle) = (0usize, 0usize);
        for &tok_idx in slice {
            let tok = self.tokens[tok_idx];
            if depth == 0 && angle == 0 {
                if tok.kind() == TokenKind::Star {
                    break;
                }
                if tok.kind() == TokenKind::Ident && is_const_binding_kw(self.text_of(tok).as_ref())
                {
                    return true;
                }
            }
            step_slice_depth(&mut depth, &mut angle, tok.kind());
        }
        false
    }

    fn declarator_is_const_binding(
        &self,
        specs: DeclSpecs,
        shared_type_const: bool,
        slice: &[usize],
    ) -> bool {
        if specs.has(DeclSpecs::CONSTEXPR)
            || specs.has(DeclSpecs::CONSTEVAL)
            || specs.has(DeclSpecs::CONSTINIT)
        {
            return true;
        }
        let (mut i, mut depth, mut angle) = (0usize, 0usize, 0usize);
        let mut last_star: Option<usize> = None;
        let mut saw_const_after_star = false;
        let mut saw_any_const = shared_type_const;

        while i < slice.len() {
            let tok = self.tokens[slice[i]];
            if depth == 0 && angle == 0 {
                if tok.kind() == TokenKind::LParen
                    && let Some(after) = self.find_matching_delim_in_slice(
                        slice,
                        i,
                        TokenKind::LParen,
                        TokenKind::RParen,
                    )
                    && after < slice.len()
                    && matches!(
                        self.tokens[slice[after]].kind(),
                        TokenKind::LParen | TokenKind::LBracket
                    )
                {
                    let inner = &slice[i + 1..after - 1];
                    if self.inner_has_star_before_ident(inner) {
                        return self.declarator_is_const_binding(
                            DeclSpecs::default(),
                            false,
                            inner,
                        );
                    }
                    i = after;
                    continue;
                }
                if tok.kind() == TokenKind::Star {
                    last_star = Some(i);
                    saw_const_after_star = false;
                } else if tok.kind() == TokenKind::Ident
                    && is_const_binding_kw(self.text_of(tok).as_ref())
                {
                    saw_any_const = true;
                    if last_star.is_some() {
                        saw_const_after_star = true;
                    }
                }
            }
            step_slice_depth(&mut depth, &mut angle, tok.kind());
            i += 1;
        }
        if last_star.is_some() { saw_const_after_star } else { saw_any_const }
    }

    fn inner_has_star_before_ident(&self, inner: &[usize]) -> bool {
        inner.iter().position(|&idx| self.tokens[idx].kind() == TokenKind::Star).is_some_and(|sp| {
            inner[sp + 1..].iter().any(|&idx| self.tokens[idx].kind() == TokenKind::Ident)
        })
    }

    fn skip_angle_in_slice(&self, slice: &[usize], start: usize) -> usize {
        let mut depth = 1usize;
        let mut k = start + 1;
        while k < slice.len() && depth > 0 {
            match self.tokens[slice[k]].kind() {
                TokenKind::LAngle => depth += 1,
                TokenKind::RAngle => depth -= 1,
                TokenKind::RShift => depth = depth.saturating_sub(2),
                _ => {}
            }
            k += 1;
        }
        k
    }

    /// Skip a single `[[...]]` attribute or attribute/macro identifier (+ optional `(...)`)
    /// in `slice[idx..end]`, returning `Some(next_idx)` when matched.
    fn try_skip_attr_or_macro_in_slice(
        &self,
        slice: &[usize],
        idx: usize,
        end: usize,
        allow_post_quals: bool,
        allow_explicit: bool,
    ) -> Option<usize> {
        let tok = self.tokens[slice[idx]];
        if tok.kind() == TokenKind::LBracket
            && idx + 1 < end
            && self.tokens[slice[idx + 1]].kind() == TokenKind::LBracket
        {
            return self
                .find_matching_delim_in_slice(slice, idx, TokenKind::LBracket, TokenKind::RBracket)
                .filter(|&after| after <= end);
        }
        if tok.kind() == TokenKind::Ident {
            let w = self.text_of(tok);
            let matched = matches!(w.as_ref(), "__attribute__" | "__attribute" | "__declspec")
                || is_macro_like_ident(w.as_ref())
                || (allow_explicit && w.as_ref() == "explicit")
                || (allow_post_quals
                    && (is_post_param_qualifier(w.as_ref()) || w.as_ref() == "_Noreturn"));
            if matched {
                return Some(self.advance_ident_with_opt_parens(slice, idx, end));
            }
        }
        None
    }

    fn compute_post_qual_tail_start(&self, slice: &[usize]) -> usize {
        let mut tail_start = 0usize;
        let mut k = 0usize;
        while k < slice.len() {
            let kind = self.tokens[slice[k]].kind();
            if matches!(kind, TokenKind::Amp | TokenKind::AmpAmp) {
                k += 1;
                continue;
            }
            if let Some(next) =
                self.try_skip_attr_or_macro_in_slice(slice, k, slice.len(), true, false)
            {
                k = next;
                continue;
            }
            k = match kind {
                TokenKind::LParen => self
                    .find_matching_delim_in_slice(slice, k, TokenKind::LParen, TokenKind::RParen)
                    .unwrap_or(k + 1),
                TokenKind::LBracket => self
                    .find_matching_delim_in_slice(
                        slice,
                        k,
                        TokenKind::LBracket,
                        TokenKind::RBracket,
                    )
                    .unwrap_or(k + 1),
                TokenKind::LAngle => self.skip_angle_in_slice(slice, k),
                _ => k + 1,
            };
            tail_start = k;
        }
        tail_start
    }

    /// Extract the declared identifier name from a non-callable declarator active-token slice
    /// in strictly O(N) time, allocating `String` at most once on return (`#528` C1, C8, B11 #3).
    pub(super) fn extract_declarator_name(&self, slice: &[usize]) -> Option<(String, ByteSpan)> {
        if slice.is_empty() {
            return None;
        }
        let mut post_qual_tail_start: Option<usize> = None;
        let (mut i, mut depth, mut angle) = (0usize, 0usize, 0usize);
        let mut last_ident: Option<Token> = None;

        while i < slice.len() {
            let tok = self.tokens[slice[i]];
            if depth == 0 && angle == 0 {
                if tok.kind() == TokenKind::LParen {
                    if let Some(after) = self.find_matching_delim_in_slice(
                        slice,
                        i,
                        TokenKind::LParen,
                        TokenKind::RParen,
                    ) {
                        let followed_by_call_or_array = after < slice.len()
                            && matches!(
                                self.tokens[slice[after]].kind(),
                                TokenKind::LParen | TokenKind::LBracket
                            );
                        let inner = &slice[i + 1..after - 1];
                        let has_star = self.inner_has_star_before_ident(inner);
                        if followed_by_call_or_array
                            && has_star
                            && let Some(found) = self.extract_declarator_name(inner)
                        {
                            return Some(found);
                        }
                        let tail_start = *post_qual_tail_start
                            .get_or_insert_with(|| self.compute_post_qual_tail_start(slice));
                        if (after >= tail_start || followed_by_call_or_array)
                            && (after < tail_start || last_ident.is_none())
                            && !has_star
                            && self.inner_is_simple_paren_declarator(inner)
                            && let Some(found) = self.extract_declarator_name(inner)
                        {
                            return Some(found);
                        }
                        if let Some(id_tok) = last_ident
                            && after >= tail_start
                        {
                            return Some((self.text_of(id_tok).into_owned(), id_tok.span()));
                        }
                        i = after;
                        continue;
                    }
                } else if tok.kind() == TokenKind::LBracket {
                    if let Some(after) = self.find_matching_delim_in_slice(
                        slice,
                        i,
                        TokenKind::LBracket,
                        TokenKind::RBracket,
                    ) {
                        i = after;
                        continue;
                    }
                } else if tok.kind() == TokenKind::Ident {
                    let word = self.text_of(tok);
                    if let Some(id_tok) = last_ident
                        && is_macro_like_ident(word.as_ref())
                        && i + 1 < slice.len()
                        && self.tokens[slice[i + 1]].kind() == TokenKind::LParen
                        && let Some(after) = self.find_matching_delim_in_slice(
                            slice,
                            i + 1,
                            TokenKind::LParen,
                            TokenKind::RParen,
                        )
                    {
                        let tail_start = *post_qual_tail_start
                            .get_or_insert_with(|| self.compute_post_qual_tail_start(slice));
                        if after >= tail_start {
                            return Some((self.text_of(id_tok).into_owned(), id_tok.span()));
                        }
                    }
                    if !is_declarator_type_kw(word.as_ref(), self.is_cpp()) {
                        last_ident = Some(tok);
                    }
                    i += 1;
                    continue;
                }
            }
            step_slice_depth(&mut depth, &mut angle, tok.kind());
            i += 1;
        }
        last_ident.map(|t| (self.text_of(t).into_owned(), t.span()))
    }

    fn inner_is_simple_paren_declarator(&self, mut inner: &[usize]) -> bool {
        while inner.len() >= 2
            && self.tokens[inner[0]].kind() == TokenKind::LParen
            && self.tokens[inner[inner.len() - 1]].kind() == TokenKind::RParen
        {
            inner = &inner[1..inner.len() - 1];
        }
        if inner.len() != 1 {
            return false;
        }
        let tok = self.tokens[inner[0]];
        tok.kind() == TokenKind::Ident
            && !is_declarator_type_kw(self.text_of(tok).as_ref(), self.is_cpp())
            && !is_dialect_keyword(self.text_of(tok).as_ref(), self.is_cpp())
    }

    fn find_matching_delim_in_slice(
        &self,
        slice: &[usize],
        start: usize,
        open: TokenKind,
        close: TokenKind,
    ) -> Option<usize> {
        let mut depth = 0usize;
        for (offset, &tok_idx) in slice[start..].iter().enumerate() {
            let kind = self.tokens[tok_idx].kind();
            if kind == open {
                depth += 1;
                if depth > MAX_NESTING_DEPTH {
                    return None;
                }
            } else if kind == close {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return Some(start + offset + 1);
                }
            }
        }
        None
    }

    #[allow(clippy::too_many_arguments)]
    fn classify_callable_header(
        &self,
        active: &[usize],
        (start, end): (usize, usize),
        top_parens: &[(usize, usize)],
        term: Option<TokenKind>,
        in_rec: bool,
        is_knr_def: bool,
        specs: DeclSpecs,
    ) -> Option<CallableInfo> {
        if top_parens.is_empty()
            || !matches!(term, Some(TokenKind::LBrace | TokenKind::Semi | TokenKind::Eq))
        {
            return None;
        }

        let (param_idx, fn_ptr_return_name, post_param_start_override) =
            self.select_callable_param_paren(active, start, end, top_parens)?;
        let (p_open, p_after) = top_parens[param_idx];

        let (name, name_span, name_start_idx, param_check_range) =
            if let Some(info) = fn_ptr_return_name {
                (info.name, info.span, p_open, info.inner_params.unwrap_or((p_open, p_after)))
            } else {
                let (n, sp, ns) = self.extract_callable_name(active, start, p_open)?;
                (n, sp, ns, (p_open, p_after))
            };

        if is_non_callable_keyword(&name, self.is_cpp()) {
            return None;
        }

        if term == Some(TokenKind::Semi) && !is_knr_def {
            let has_return_type_tokens = name_start_idx > start || specs.any();
            let is_ctor_or_dtor = in_rec
                && (name.starts_with('~')
                    || self.enclosing_record_type_name() == Some(name.as_str()));
            let is_conversion_op =
                self.is_cpp() && (name.starts_with("operator ") || name.contains("::operator "));
            if !has_return_type_tokens && !is_ctor_or_dtor && !is_conversion_op {
                return None;
            }
            let (check_open, check_after) = param_check_range;
            if !self.params_look_like_declaration(active, check_open + 1, check_after - 1) {
                return None;
            }
        }

        let mut modifiers = self.collect_callable_spec_modifiers(specs);
        let post_start = post_param_start_override.unwrap_or(p_after);
        if !is_knr_def && !self.validate_post_param_suffix(active, post_start, end, &mut modifiers)
        {
            return None;
        }

        let kind = self.resolve_callable_kind(
            active,
            start,
            name_start_idx,
            &name,
            in_rec,
            specs,
            &mut modifiers,
        );
        Some(CallableInfo { kind, name, name_span, modifiers })
    }

    fn select_callable_param_paren(
        &self,
        active: &[usize],
        start: usize,
        end: usize,
        top_parens: &[(usize, usize)],
    ) -> Option<(usize, Option<FnPtrReturnName>, Option<usize>)> {
        let mut wrapper_floor = start;
        let is_conv_to_fn_ptr = self.is_cpp()
            && top_parens.len() >= 3
            && active[start..top_parens[0].0]
                .iter()
                .any(|&idx| self.is_ident(self.tokens[idx], "operator"));

        for (idx, &(p_open, p_after)) in top_parens.iter().enumerate() {
            if is_conv_to_fn_ptr && idx + 1 < top_parens.len() {
                continue;
            }
            if p_open > start && self.tokens[active[p_open - 1]].kind() == TokenKind::Ident {
                let prev_w = self.text_of(self.tokens[active[p_open - 1]]);
                if (self.is_cpp() && prev_w.as_ref() == "operator")
                    || is_attr_or_type_paren_kw(prev_w.as_ref(), self.is_cpp())
                {
                    continue;
                }
            }
            let followed_by_paren = idx + 1 < top_parens.len() && top_parens[idx + 1].0 == p_after;
            let followed_by_bracket =
                p_after < end && self.tokens[active[p_after]].kind() == TokenKind::LBracket;
            if followed_by_paren || followed_by_bracket {
                let inner = &active[p_open + 1..p_after - 1];
                if inner.iter().any(|&idx| self.tokens[idx].kind() == TokenKind::Star) {
                    if let Some((n, sp, inner_open, inner_after)) =
                        self.extract_fn_returning_fn_ptr(active, p_open + 1, p_after - 1)
                    {
                        let mut tail = p_after;
                        while tail < end {
                            let next = match self.tokens[active[tail]].kind() {
                                TokenKind::LParen => self.find_matching_delim_in_slice(
                                    active,
                                    tail,
                                    TokenKind::LParen,
                                    TokenKind::RParen,
                                ),
                                TokenKind::LBracket => self.find_matching_delim_in_slice(
                                    active,
                                    tail,
                                    TokenKind::LBracket,
                                    TokenKind::RBracket,
                                ),
                                _ => None,
                            };
                            if let Some(next_t) = next {
                                tail = next_t;
                            } else {
                                break;
                            }
                        }
                        return Some((
                            idx,
                            Some(FnPtrReturnName {
                                name: n,
                                span: sp,
                                inner_params: Some((inner_open, inner_after)),
                            }),
                            Some(tail),
                        ));
                    }
                    return None;
                }
                if followed_by_paren
                    && let Some((pn, psp)) =
                        self.extract_parenthesized_callable_name(active, p_open + 1, p_after - 1)
                {
                    return Some((
                        idx + 1,
                        Some(FnPtrReturnName { name: pn, span: psp, inner_params: None }),
                        None,
                    ));
                }
            }
            // Leading attribute/return-type macro wrapper (`PyAPI_FUNC(PyObject *) fn(...)`,
            // `Py_DEPRECATED(3.16) PyAPI_FUNC(PyObject *) PyGen_New(...)`).
            if p_open == wrapper_floor + 1 && idx + 1 < top_parens.len() {
                let next_open = top_parens[idx + 1].0;
                let trailing_attr = next_open > p_after
                    && self.tokens[active[next_open - 1]].kind() == TokenKind::Ident
                    && {
                        let nw = self.text_of(self.tokens[active[next_open - 1]]);
                        matches!(nw.as_ref(), "__attribute__" | "__attribute" | "__declspec")
                            || (idx + 2 == top_parens.len()
                                && is_macro_like_ident(nw.as_ref())
                                && !is_macro_like_ident(
                                    self.text_of(self.tokens[active[wrapper_floor]]).as_ref(),
                                ))
                    };
                if !trailing_attr
                    && next_open > p_after
                    && active[p_after..next_open].iter().any(|&tok_idx| {
                        let t = self.tokens[tok_idx];
                        t.kind() == TokenKind::Ident
                            && !is_post_param_qualifier(self.text_of(t).as_ref())
                    })
                    && !active[p_after..next_open]
                        .iter()
                        .any(|&tok_idx| self.tokens[tok_idx].kind() == TokenKind::Arrow)
                {
                    wrapper_floor = p_after;
                    continue;
                }
            }
            return Some((idx, None, None));
        }
        None
    }

    fn collect_callable_spec_modifiers(&self, specs: DeclSpecs) -> Vec<String> {
        let mut modifiers = Vec::new();
        if let Some(acc) = self.enclosing_record_access()
            && !specs.has(DeclSpecs::FRIEND)
        {
            modifiers.push(acc.to_owned());
        }
        for (flag, label) in [
            (DeclSpecs::FRIEND, "friend"),
            (DeclSpecs::TEMPLATE, "template"),
            (DeclSpecs::EXPORT, "export"),
            (DeclSpecs::STATIC, "static"),
            (DeclSpecs::INLINE, "inline"),
            (DeclSpecs::EXTERN, "extern"),
            (DeclSpecs::VIRTUAL, "virtual"),
            (DeclSpecs::EXPLICIT, "explicit"),
            (DeclSpecs::CONSTEXPR, "constexpr"),
            (DeclSpecs::CONSTEVAL, "consteval"),
        ] {
            if specs.has(flag) {
                modifiers.push(label.to_owned());
            }
        }
        modifiers
    }

    fn validate_post_param_suffix(
        &self,
        active: &[usize],
        start: usize,
        end: usize,
        modifiers: &mut Vec<String>,
    ) -> bool {
        let mut j = start;
        while j < end {
            let t = self.tokens[active[j]];
            match t.kind() {
                TokenKind::Arrow => break,
                TokenKind::Amp | TokenKind::AmpAmp => j += 1,
                TokenKind::Ident if self.is_cpp() && self.text_of(t).as_ref() == "requires" => {
                    break;
                }
                TokenKind::Ident if self.is_cpp() && self.text_of(t).as_ref() == "try" => j += 1,
                TokenKind::Ident => {
                    let w = self.text_of(t);
                    match w.as_ref() {
                        "const" | "override" | "final" => {
                            push_unique(modifiers, w.as_ref());
                            j += 1;
                            continue;
                        }
                        "noexcept" => {
                            push_unique(modifiers, "noexcept");
                            j = self.advance_ident_with_opt_parens(active, j, end);
                            continue;
                        }
                        "volatile" | "_Noreturn" => {
                            j += 1;
                            continue;
                        }
                        _ if w.as_ref().starts_with("__") => {
                            j = self.advance_ident_with_opt_parens(active, j, end);
                            continue;
                        }
                        _ => {}
                    }
                    let Some(next) =
                        self.try_skip_attr_or_macro_in_slice(active, j, end, true, false)
                    else {
                        return false;
                    };
                    j = next;
                }
                _ => {
                    let Some(next) =
                        self.try_skip_attr_or_macro_in_slice(active, j, end, true, false)
                    else {
                        return false;
                    };
                    j = next;
                }
            }
        }
        true
    }

    fn advance_ident_with_opt_parens(&self, active: &[usize], idx: usize, end: usize) -> usize {
        let next = idx + 1;
        if next < end
            && self.tokens[active[next]].kind() == TokenKind::LParen
            && let Some(after) = self.find_matching_delim_in_slice(
                active,
                next,
                TokenKind::LParen,
                TokenKind::RParen,
            )
            && after <= end
        {
            return after;
        }
        next
    }

    #[allow(clippy::too_many_arguments)]
    fn resolve_callable_kind(
        &self,
        active: &[usize],
        start: usize,
        name_start_idx: usize,
        name: &str,
        in_rec: bool,
        specs: DeclSpecs,
        modifiers: &mut Vec<String>,
    ) -> EntityKind {
        if specs.has(DeclSpecs::FRIEND) {
            return EntityKind::Function;
        }
        if in_rec {
            if name.starts_with('~') {
                push_unique(modifiers, "destructor");
                return EntityKind::Method;
            }
            if self.enclosing_record_type_name() == Some(name)
                && self.slice_is_only_ctor_prefixes(active, start, name_start_idx)
            {
                return EntityKind::Constructor;
            }
            return EntityKind::Method;
        }
        if let Some(qual_split) = find_last_top_level_scope_sep(name) {
            push_unique(modifiers, "out_of_line");
            let qual_clean = strip_top_level_angles(&name[..qual_split]);
            let prev_base = qual_clean.rsplit("::").next().unwrap_or(qual_clean.as_ref());
            let last_base = name[qual_split + 2..].split('<').next().unwrap_or("");
            if last_base.starts_with('~') {
                push_unique(modifiers, "destructor");
                return EntityKind::Method;
            }
            if !prev_base.is_empty()
                && prev_base == last_base
                && self.slice_is_only_ctor_prefixes(active, start, name_start_idx)
            {
                return EntityKind::Constructor;
            }
            let (qual_hash, prev_hash) = (hash_name(qual_clean.as_ref()), hash_name(prev_base));
            if (self.known_namespaces.contains(&qual_hash)
                || self.known_namespaces.contains(&prev_hash))
                && !self.known_records.contains(&qual_hash)
                && !self.known_records.contains(&prev_hash)
            {
                return EntityKind::Function;
            }
            return EntityKind::Method;
        }
        EntityKind::Function
    }

    fn slice_is_only_ctor_prefixes(&self, active: &[usize], start: usize, end: usize) -> bool {
        let mut j = start;
        while j < end {
            let Some(next) = self.try_skip_attr_or_macro_in_slice(active, j, end, false, true)
            else {
                return false;
            };
            j = next;
        }
        true
    }

    fn extract_parenthesized_callable_name(
        &self,
        active: &[usize],
        start: usize,
        end: usize,
    ) -> Option<(String, ByteSpan)> {
        if start >= end || self.tokens[active[end - 1]].kind() != TokenKind::Ident {
            return None;
        }
        let mut saw_ident = false;
        for &idx in &active[start..end] {
            match self.tokens[idx].kind() {
                TokenKind::Ident => saw_ident = true,
                TokenKind::ColonColon | TokenKind::Tilde => {}
                _ => return None,
            }
        }
        if !saw_ident {
            return None;
        }
        let span = ByteSpan::new(
            self.tokens[active[start]].span().start,
            self.tokens[active[end - 1]].span().end,
        );
        let name = normalize_callable_name(token_text(self.text, span).as_ref());
        (!name.is_empty() && !is_dialect_keyword(&name, self.is_cpp())).then_some((name, span))
    }

    fn extract_fn_returning_fn_ptr(
        &self,
        active: &[usize],
        start: usize,
        end: usize,
    ) -> Option<(String, ByteSpan, usize, usize)> {
        let mut saw_star = false;
        let mut i = start;
        while i < end {
            let tok = self.tokens[active[i]];
            match tok.kind() {
                TokenKind::Star => {
                    saw_star = true;
                    i += 1;
                }
                TokenKind::LBracket
                    if i + 1 < end && self.tokens[active[i + 1]].kind() == TokenKind::LBracket =>
                {
                    i = self
                        .find_matching_delim_in_slice(
                            active,
                            i,
                            TokenKind::LBracket,
                            TokenKind::RBracket,
                        )
                        .unwrap_or(i + 1);
                }
                TokenKind::Ident => {
                    let w = self.text_of(tok);
                    let is_attr =
                        matches!(w.as_ref(), "__attribute__" | "__attribute" | "__declspec");
                    if i + 1 < end
                        && self.tokens[active[i + 1]].kind() == TokenKind::LParen
                        && let Some(after) = self.find_matching_delim_in_slice(
                            active,
                            i + 1,
                            TokenKind::LParen,
                            TokenKind::RParen,
                        )
                        && after <= end
                    {
                        if is_attr || !saw_star || is_dialect_keyword(w.as_ref(), self.is_cpp()) {
                            i = after;
                            continue;
                        }
                        let qual_start = self.walk_back_qualifier_in_slice(active, start, i);
                        let span = ByteSpan::new(
                            self.tokens[active[qual_start]].span().start,
                            tok.span().end,
                        );
                        let name = normalize_callable_name(token_text(self.text, span).as_ref());
                        return Some((name, span, i + 1, after));
                    }
                    i += 1;
                }
                _ => i += 1,
            }
        }
        None
    }

    fn extract_callable_name(
        &self,
        active: &[usize],
        header_start: usize,
        p_open: usize,
    ) -> Option<(String, ByteSpan, usize)> {
        if p_open <= header_start {
            return None;
        }
        // Strip trailing `[[...]]` attribute blocks before `(` (`int foo [[nodiscard]] (int x)`).
        let mut effective_end = p_open;
        while effective_end >= header_start + 4
            && self.tokens[active[effective_end - 1]].kind() == TokenKind::RBracket
            && self.tokens[active[effective_end - 2]].kind() == TokenKind::RBracket
        {
            let Some(attr_open) =
                self.walk_back_double_bracket_attr(active, header_start, effective_end - 1)
            else {
                break;
            };
            effective_end = attr_open;
        }
        if effective_end <= header_start {
            return None;
        }

        if self.is_cpp() {
            let mut k = effective_end;
            while k > header_start {
                k -= 1;
                let t = self.tokens[active[k]];
                if t.kind() == TokenKind::Ident && self.text_of(t).as_ref() == "operator" {
                    let qual_start = self.walk_back_qualifier_in_slice(active, header_start, k);
                    let span = ByteSpan::new(
                        self.tokens[active[qual_start]].span().start,
                        self.tokens[active[effective_end - 1]].span().end,
                    );
                    let name = normalize_callable_name(token_text(self.text, span).as_ref());
                    return Some((name, span, qual_start));
                }
                if t.kind() == TokenKind::Comma {
                    if k > header_start && self.is_ident(self.tokens[active[k - 1]], "operator") {
                        continue;
                    }
                    break;
                }
                if t.kind() == TokenKind::RParen {
                    let is_op_call = k == effective_end - 1
                        && k >= header_start + 2
                        && self.tokens[active[k - 1]].kind() == TokenKind::LParen
                        && self.is_ident(self.tokens[active[k - 2]], "operator");
                    let is_conv_fn_ptr = k == effective_end - 1
                        && active[header_start..k]
                            .iter()
                            .any(|&idx| self.is_ident(self.tokens[idx], "operator"))
                        && active[header_start..k]
                            .iter()
                            .any(|&idx| self.tokens[idx].kind() == TokenKind::Star);
                    if is_op_call || is_conv_fn_ptr {
                        continue;
                    }
                    break;
                }
                if matches!(t.kind(), TokenKind::Semi | TokenKind::LBrace) {
                    break;
                }
            }
        }

        let mut name_end_idx = effective_end - 1;
        if matches!(self.tokens[active[name_end_idx]].kind(), TokenKind::RAngle | TokenKind::RShift)
            && let Some(ang_open) =
                self.walk_back_angle_brackets_in_slice(active, header_start, name_end_idx)
            && ang_open > header_start
        {
            name_end_idx = ang_open - 1;
        }
        if self.tokens[active[name_end_idx]].kind() != TokenKind::Ident {
            return None;
        }
        let mut name_start_idx = name_end_idx;
        if name_start_idx > header_start
            && self.tokens[active[name_start_idx - 1]].kind() == TokenKind::Tilde
        {
            name_start_idx -= 1;
        }
        name_start_idx = self.walk_back_qualifier_in_slice(active, header_start, name_start_idx);
        let span = ByteSpan::new(
            self.tokens[active[name_start_idx]].span().start,
            self.tokens[active[name_end_idx]].span().end,
        );
        let name = normalize_callable_name(token_text(self.text, span).as_ref());
        (!name.is_empty()).then_some((name, span, name_start_idx))
    }

    fn walk_back_double_bracket_attr(
        &self,
        active: &[usize],
        floor: usize,
        close_idx: usize,
    ) -> Option<usize> {
        let mut depth = 0usize;
        for i in (floor..=close_idx).rev() {
            match self.tokens[active[i]].kind() {
                TokenKind::RBracket => depth += 1,
                TokenKind::LBracket => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        return (i + 1 < close_idx
                            && self.tokens[active[i + 1]].kind() == TokenKind::LBracket)
                            .then_some(i);
                    }
                }
                _ => {}
            }
        }
        None
    }

    fn walk_back_qualifier_in_slice(
        &self,
        active: &[usize],
        floor: usize,
        mut idx: usize,
    ) -> usize {
        while idx >= floor + 2 && self.tokens[active[idx - 1]].kind() == TokenKind::ColonColon {
            let mut prev = idx - 2;
            if matches!(self.tokens[active[prev]].kind(), TokenKind::RAngle | TokenKind::RShift) {
                let Some(ang_open) = self.walk_back_angle_brackets_in_slice(active, floor, prev)
                else {
                    break;
                };
                if ang_open <= floor {
                    break;
                }
                prev = ang_open - 1;
            }
            if self.tokens[active[prev]].kind() == TokenKind::Ident {
                idx = prev;
            } else {
                break;
            }
        }
        idx
    }

    fn walk_back_angle_brackets_in_slice(
        &self,
        active: &[usize],
        floor: usize,
        close_idx: usize,
    ) -> Option<usize> {
        let mut depth = match self.tokens[active[close_idx]].kind() {
            TokenKind::RAngle => 1usize,
            TokenKind::RShift => 2usize,
            _ => return None,
        };
        for i in (floor..close_idx).rev() {
            match self.tokens[active[i]].kind() {
                TokenKind::LAngle => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        return Some(i);
                    }
                }
                TokenKind::RAngle => depth += 1,
                TokenKind::RShift => depth += 2,
                TokenKind::Semi | TokenKind::LBrace | TokenKind::RBrace => return None,
                _ => {}
            }
        }
        None
    }

    fn params_look_like_declaration(&self, active: &[usize], start: usize, end: usize) -> bool {
        if start >= end {
            return true;
        }
        let (mut i, mut depth, mut angle) = (start, 0usize, 0usize);
        let mut arg_start = start;
        let mut in_default_expr = false;

        while i <= end {
            let at_sep = i == end
                || (depth == 0 && angle == 0 && self.tokens[active[i]].kind() == TokenKind::Comma);
            if at_sep {
                if arg_start < i {
                    let first = self.tokens[active[arg_start]];
                    if matches!(
                        first.kind(),
                        TokenKind::Number
                            | TokenKind::StringLit
                            | TokenKind::CharLit
                            | TokenKind::Amp
                            | TokenKind::AmpAmp
                            | TokenKind::Star
                            | TokenKind::Bang
                            | TokenKind::Op
                            | TokenKind::Tilde
                    ) {
                        return false;
                    }
                    if first.kind() == TokenKind::Ident {
                        let w = self.text_of(first);
                        if matches!(w.as_ref(), "true" | "false" | "nullptr" | "NULL")
                            || (w.as_ref() == "this" && i == arg_start + 1)
                        {
                            return false;
                        }
                    }
                    if !in_default_expr && self.arg_slice_is_expression(active, arg_start, i) {
                        return false;
                    }
                }
                arg_start = i + 1;
                in_default_expr = false;
                i += 1;
                continue;
            }
            let kind = self.tokens[active[i]].kind();
            if depth == 0 && angle == 0 && kind == TokenKind::Eq {
                in_default_expr = true;
            }
            step_slice_depth(&mut depth, &mut angle, kind);
            i += 1;
        }
        true
    }

    fn arg_slice_is_expression(&self, active: &[usize], start: usize, end: usize) -> bool {
        let (mut depth, mut angle) = (0usize, 0usize);
        for &idx in &active[start..end] {
            let kind = self.tokens[idx].kind();
            if depth == 0 && angle == 0 {
                match kind {
                    TokenKind::Eq => return false,
                    TokenKind::Dot
                    | TokenKind::Arrow
                    | TokenKind::Question
                    | TokenKind::Op
                    | TokenKind::Le
                    | TokenKind::Ge
                    | TokenKind::LShift
                    | TokenKind::Spaceship
                    | TokenKind::StringLit
                    | TokenKind::CharLit
                    | TokenKind::Number => return true,
                    _ => {}
                }
            }
            step_slice_depth(&mut depth, &mut angle, kind);
        }
        false
    }

    fn looks_like_bitfield_colon(&self) -> bool {
        self.in_record() && self.peek_at(1).is_some_and(|t| t.kind() == TokenKind::Number)
    }

    fn prev_is_operator_kw(&self) -> bool {
        self.is_cpp() && self.pos > 0 && self.is_ident(self.tokens[self.pos - 1], "operator")
    }

    fn looks_like_knr_params(&self, active: &[usize], top_parens: &[(usize, usize)]) -> bool {
        let Some(&(p_open, p_after)) = top_parens.last() else {
            return false;
        };
        if p_open + 1 >= p_after - 1 {
            return false;
        }
        let mut expect_ident = true;
        for &idx in &active[p_open + 1..p_after - 1] {
            let t = self.tokens[idx];
            if expect_ident {
                if t.kind() != TokenKind::Ident || is_c_keyword(self.text_of(t).as_ref()) {
                    return false;
                }
                expect_ident = false;
            } else if t.kind() == TokenKind::Comma {
                expect_ident = true;
            } else {
                return false;
            }
        }
        !expect_ident
    }

    fn try_skip_knr_decls_to_brace(&mut self) -> Result<bool, FileOutcome> {
        if !self.peek().is_some_and(|t| t.kind() == TokenKind::Semi) {
            return Ok(false);
        }
        self.pos += 1;
        let mut decls = 1usize;
        while decls <= 64 {
            match self.peek().map(Token::kind) {
                Some(TokenKind::LBrace) => return Ok(true),
                Some(TokenKind::RBrace) | None => return Ok(false),
                _ => {}
            }
            let mut depth = 0usize;
            while let Some(t) = self.peek() {
                match t.kind() {
                    TokenKind::Semi if depth == 0 => {
                        self.pos += 1;
                        decls += 1;
                        break;
                    }
                    TokenKind::LBrace | TokenKind::RBrace | TokenKind::Eq if depth == 0 => {
                        return Ok(false);
                    }
                    TokenKind::LParen | TokenKind::LBracket => {
                        depth += 1;
                        if depth > MAX_NESTING_DEPTH {
                            return Err(nesting_cap_err());
                        }
                        self.pos += 1;
                    }
                    TokenKind::RParen | TokenKind::RBracket => {
                        depth = depth.saturating_sub(1);
                        self.pos += 1;
                    }
                    _ => self.pos += 1,
                }
            }
        }
        Ok(false)
    }
}

fn step_slice_depth(depth: &mut usize, angle: &mut usize, kind: TokenKind) {
    match kind {
        TokenKind::LParen | TokenKind::LBracket | TokenKind::LBrace => *depth += 1,
        TokenKind::RParen | TokenKind::RBracket | TokenKind::RBrace => {
            *depth = depth.saturating_sub(1);
        }
        TokenKind::LAngle if *depth == 0 => *angle += 1,
        TokenKind::RAngle if *depth == 0 => *angle = angle.saturating_sub(1),
        TokenKind::RShift if *depth == 0 => *angle = angle.saturating_sub(2),
        _ => {}
    }
}

const fn is_template_follow(kind: TokenKind) -> bool {
    matches!(
        kind,
        TokenKind::ColonColon
            | TokenKind::LParen
            | TokenKind::LBrace
            | TokenKind::RParen
            | TokenKind::Comma
            | TokenKind::Semi
            | TokenKind::RAngle
            | TokenKind::RShift
    )
}

fn is_const_binding_kw(w: &str) -> bool {
    matches!(w, "const" | "__const" | "constexpr" | "constinit")
}

fn is_attr_or_type_paren_kw(w: &str, is_cpp: bool) -> bool {
    matches!(
        w,
        "__attribute__"
            | "__attribute"
            | "__declspec"
            | "_Alignas"
            | "sizeof"
            | "typeof"
            | "__typeof__"
            | "_Atomic"
    ) || (is_cpp && matches!(w, "noexcept" | "alignas" | "explicit" | "decltype"))
}

fn collect_data_modifiers_without_const(
    specs: DeclSpecs,
    access: Option<&'static str>,
) -> Vec<String> {
    let mut mods = Vec::new();
    if let Some(acc) = access {
        mods.push(acc.to_owned());
    }
    for (flag, label) in [
        (DeclSpecs::STATIC, "static"),
        (DeclSpecs::EXTERN, "extern"),
        (DeclSpecs::INLINE, "inline"),
        (DeclSpecs::CONSTEXPR, "constexpr"),
        (DeclSpecs::CONSTINIT, "constinit"),
        (DeclSpecs::MUTABLE, "mutable"),
    ] {
        if specs.has(flag) {
            mods.push(label.to_owned());
        }
    }
    mods
}

fn is_macro_invocation_only(start: usize, end: usize, top_parens: &[(usize, usize)]) -> bool {
    top_parens.len() == 1 && top_parens[0].0 == start + 1 && top_parens[0].1 == end
}

fn is_bitfield_builtin_type_kw(w: &str) -> bool {
    matches!(
        w,
        "int"
            | "unsigned"
            | "signed"
            | "char"
            | "short"
            | "long"
            | "bool"
            | "_Bool"
            | "struct"
            | "union"
            | "enum"
            | "wchar_t"
            | "char8_t"
            | "char16_t"
            | "char32_t"
    )
}

fn is_declarator_type_kw(word: &str, is_cpp: bool) -> bool {
    matches!(
        word,
        "const"
            | "__const"
            | "volatile"
            | "restrict"
            | "__restrict"
            | "__restrict__"
            | "struct"
            | "union"
            | "enum"
            | "unsigned"
            | "signed"
            | "short"
            | "long"
            | "int"
            | "char"
            | "void"
            | "float"
            | "double"
            | "bool"
            | "_Bool"
            | "auto"
            | "_Atomic"
            | "__attribute__"
            | "__attribute"
            | "__declspec"
    ) || (is_cpp && matches!(word, "class" | "typename" | "noexcept"))
}

fn is_post_param_qualifier(s: &str) -> bool {
    matches!(s, "const" | "volatile" | "noexcept" | "override" | "final" | "requires" | "throw")
}

fn is_non_callable_keyword(s: &str, is_cpp: bool) -> bool {
    matches!(
        s,
        "if" | "else"
            | "for"
            | "while"
            | "do"
            | "switch"
            | "case"
            | "return"
            | "sizeof"
            | "alignof"
            | "typeof"
            | "__typeof__"
            | "static_assert"
            | "_Static_assert"
            | "_Atomic"
    ) || (is_cpp
        && matches!(
            s,
            "decltype"
                | "catch"
                | "throw"
                | "delete"
                | "new"
                | "co_return"
                | "co_await"
                | "co_yield"
                | "requires"
                | "noexcept"
        ))
}

fn find_last_top_level_scope_sep(name: &str) -> Option<usize> {
    let bytes = name.as_bytes();
    let (mut angle, mut last, mut i) = (0usize, None, 0usize);
    while i < bytes.len() {
        match bytes[i] {
            b'<' => angle += 1,
            b'>' => angle = angle.saturating_sub(1),
            b':' if angle == 0 && bytes.get(i + 1) == Some(&b':') => {
                last = Some(i);
                i += 2;
                continue;
            }
            _ => {}
        }
        i += 1;
    }
    last
}

fn strip_top_level_angles(s: &str) -> Cow<'_, str> {
    if !s.contains('<') {
        return Cow::Borrowed(s);
    }
    let mut out = String::with_capacity(s.len());
    let mut depth = 0usize;
    for ch in s.chars() {
        match ch {
            '<' => depth += 1,
            '>' => depth = depth.saturating_sub(1),
            _ if depth == 0 => out.push(ch),
            _ => {}
        }
    }
    Cow::Owned(out)
}

pub(super) fn normalize_callable_name(raw: &str) -> String {
    if !raw.bytes().any(|b| b.is_ascii_whitespace()) {
        return raw.to_owned();
    }
    let words: Vec<&str> = raw.split_whitespace().collect();
    let mut collapsed = String::with_capacity(raw.len());
    for (idx, word) in words.iter().enumerate() {
        if idx > 0 {
            let prev = words[idx - 1];
            let no_space_before = word.starts_with("::")
                && !matches!(
                    prev,
                    "operator"
                        | "const"
                        | "volatile"
                        | "struct"
                        | "class"
                        | "union"
                        | "enum"
                        | "typename"
                        | "unsigned"
                        | "signed"
                        | "long"
                        | "short"
                );
            if !prev.ends_with("::") && !no_space_before {
                collapsed.push(' ');
            }
        }
        collapsed.push_str(word);
    }
    if let Some(pos) = collapsed.rfind("operator ") {
        let valid_boundary = pos == 0 || collapsed[..pos].ends_with("::");
        let after = &collapsed[pos + "operator ".len()..];
        if valid_boundary
            && !after.starts_with("::")
            && after.starts_with(|c: char| !c.is_ascii_alphanumeric() && c != '_')
        {
            collapsed = format!("{}operator{after}", &collapsed[..pos]);
        }
    }
    if let Some(pos) = collapsed.find("operator\"\" ") {
        collapsed =
            format!("{}{}", &collapsed[..pos + "operator\"\"".len()], &collapsed[pos + 11..]);
    }
    collapsed
}
