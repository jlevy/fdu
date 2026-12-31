//! JavaScript, JSX, TypeScript, and TSX code-structure extractor (`oxc_parser`).

use oxc_allocator::Allocator;
use oxc_ast::AstKind;
use oxc_ast::ast::{
    AccessorProperty, AccessorPropertyType, BindingPattern, Class, Declaration,
    ExportAllDeclaration, ExportDeclaration, ExportDefaultDeclaration,
    ExportDefaultDeclarationKind, ExportFromDeclaration, Expression, ImportDeclaration,
    MethodDefinition, MethodDefinitionKind, MethodDefinitionType, Program, PropertyDefinition,
    PropertyDefinitionType, PropertyKey, Statement, StringLiteral, TSAccessibility,
    TSEnumDeclaration, TSEnumMemberName, TSExternalModuleDeclaration, TSInterfaceDeclaration,
    TSMethodSignatureKind, TSModuleBlock, TSNamespaceDeclaration, TSSignature,
    TSTypeAliasDeclaration, VariableDeclaration,
};
use oxc_ast_visit::{Visit, walk};
use oxc_parser::Parser;
use oxc_span::{GetSpan, SourceType, Span};

use super::{
    ByteSpan, EntityKind, ExtractionLimits, FileOutcome, FileStructure, LineIndex,
    MAX_FILE_RELATION_TARGET_BYTES, RelationKind, StructureEntity, StructureExtractor,
    StructureLanguage, StructureRelation, check_recursion_preflight, decode_utf8,
    enforce_per_file_limits,
};

/// Maximum retained `oxc` arena capacity between files on a worker thread.
const MAX_RETAINED_OXC_ARENA_BYTES: usize = 4 * 1024 * 1024;

/// Reusable per-worker `oxc` arena for JS/JSX/TS/TSX batch graph extraction.
#[derive(Default)]
pub(crate) struct JsTsWorker {
    allocator: Allocator,
}

impl JsTsWorker {
    pub(crate) fn extract(
        &mut self,
        language: StructureLanguage,
        source: &[u8],
        limits: &ExtractionLimits,
    ) -> FileOutcome {
        let outcome = extract_with_allocator(&mut self.allocator, language, source, limits);
        if self.allocator.capacity() > MAX_RETAINED_OXC_ARENA_BYTES {
            self.allocator = Allocator::default();
        } else {
            self.allocator.reset();
        }
        outcome
    }
}

/// Pure-Rust JS/JSX/TS/TSX declaration and relation extractor backed by `oxc_parser`.
pub(super) struct JsTsExtractor;

impl StructureExtractor for JsTsExtractor {
    fn id(&self) -> &'static str {
        "oxc-js-ts"
    }

    fn version(&self) -> u16 {
        1
    }

    fn languages(&self) -> &'static [StructureLanguage] {
        &[
            StructureLanguage::JavaScript,
            StructureLanguage::Jsx,
            StructureLanguage::TypeScript,
            StructureLanguage::Tsx,
        ]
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
        let mut allocator = Allocator::default();
        extract_with_allocator(&mut allocator, language, source, limits)
    }
}

fn extract_with_allocator(
    allocator: &mut Allocator,
    language: StructureLanguage,
    source: &[u8],
    limits: &ExtractionLimits,
) -> FileOutcome {
    let Some(source_type) = source_type_for(language) else {
        return FileOutcome::Inapplicable;
    };
    if source.len() > limits.max_file_bytes {
        return FileOutcome::Capped(format!(
            "file is {} bytes, exceeding max_file_bytes ({})",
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

    let ts_error = {
        let parsed = Parser::new(allocator, text, source_type).parse();
        if !parsed.fatal_error && parsed.diagnostics.is_empty() {
            return extract_from_program(language, source, text, &parsed.program, limits);
        }
        parsed.diagnostics.first().map_or_else(|| "parse error".to_owned(), ToString::to_string)
    };
    if language == StructureLanguage::TypeScript {
        // Valid `.d.ts`/`.d.mts`/`.d.cts` files allow ambient exports without
        // redundant `declare` keywords; retry once under `SourceType::d_ts()`
        // after resetting the arena.
        allocator.reset();
        let dts_parsed = Parser::new(allocator, text, SourceType::d_ts()).parse();
        if !dts_parsed.fatal_error && dts_parsed.diagnostics.is_empty() {
            return extract_from_program(language, source, text, &dts_parsed.program, limits);
        }
    }
    FileOutcome::ParseError(ts_error)
}

fn extract_from_program(
    language: StructureLanguage,
    source: &[u8],
    text: &str,
    program: &Program<'_>,
    limits: &ExtractionLimits,
) -> FileOutcome {
    let line_idx = LineIndex::new(source);
    let mut visitor = JsTsVisitor::new(text, &line_idx, *limits);
    visitor.visit_program(program);

    if let Some(reason) = visitor.capped {
        return FileOutcome::Capped(reason);
    }
    if let Err(outcome) = enforce_per_file_limits(&visitor.entities, &visitor.relations, limits) {
        return outcome;
    }

    FileOutcome::Admitted(FileStructure::new(language, visitor.entities, visitor.relations))
}

const fn source_type_for(language: StructureLanguage) -> Option<SourceType> {
    match language {
        StructureLanguage::JavaScript => Some(SourceType::unambiguous()),
        StructureLanguage::Jsx => Some(SourceType::jsx()),
        StructureLanguage::TypeScript => Some(SourceType::ts()),
        StructureLanguage::Tsx => Some(SourceType::tsx()),
        _ => None,
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ExportModifier {
    Named,
    Default,
}

const fn to_byte_span(span: Span) -> ByteSpan {
    ByteSpan::new(span.start as usize, span.end as usize)
}

fn push_export_modifiers(modifiers: &mut Vec<String>, export: Option<ExportModifier>) {
    match export {
        Some(ExportModifier::Named) => modifiers.push("export".to_owned()),
        Some(ExportModifier::Default) => {
            modifiers.push("export".to_owned());
            modifiers.push("default".to_owned());
        }
        None => {}
    }
}

fn push_accessibility(modifiers: &mut Vec<String>, accessibility: Option<TSAccessibility>) {
    match accessibility {
        Some(TSAccessibility::Public) => modifiers.push("public".to_owned()),
        Some(TSAccessibility::Protected) => modifiers.push("protected".to_owned()),
        Some(TSAccessibility::Private) => modifiers.push("private".to_owned()),
        None => {}
    }
}

fn string_literal_text(lit: &StringLiteral<'_>) -> String {
    lit.value.as_str().map_or_else(|| lit.value.display().to_string(), str::to_owned)
}

fn unwrap_ts_expr<'r, 'a>(mut expr: &'r Expression<'a>) -> &'r Expression<'a> {
    loop {
        match expr {
            Expression::ParenthesizedExpression(paren) => expr = &paren.expression,
            Expression::TSAsExpression(as_expr) => expr = &as_expr.expression,
            Expression::TSSatisfiesExpression(sat) => expr = &sat.expression,
            Expression::TSTypeAssertion(assert) => expr = &assert.expression,
            _ => return expr,
        }
    }
}

struct JsTsVisitor<'src> {
    source: &'src str,
    line_idx: &'src LineIndex,
    limits: ExtractionLimits,
    entities: Vec<StructureEntity>,
    relations: Vec<StructureRelation>,
    relation_target_bytes: usize,
    capped: Option<String>,
    parent_stack: Vec<usize>,
    pending_export: Option<ExportModifier>,
    skip_function_spans: Vec<Span>,
    function_pushed_parent: Vec<bool>,
}

impl<'src> JsTsVisitor<'src> {
    fn new(source: &'src str, line_idx: &'src LineIndex, limits: ExtractionLimits) -> Self {
        Self {
            source,
            line_idx,
            limits,
            entities: Vec::new(),
            relations: Vec::new(),
            relation_target_bytes: 0,
            capped: None,
            parent_stack: Vec::new(),
            pending_export: None,
            skip_function_spans: Vec::new(),
            function_pushed_parent: Vec::new(),
        }
    }

    fn slice_span(&self, span: Span) -> &'src str {
        let start = span.start as usize;
        let end = span.end as usize;
        self.source.get(start..end).unwrap_or("")
    }

    fn push_entity(
        &mut self,
        kind: EntityKind,
        name: impl Into<String>,
        decl_span: Span,
        name_span: Span,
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
        let byte_span = to_byte_span(decl_span);
        let line_span = self.line_idx.line_span(byte_span);
        let idx = self.entities.len();
        self.entities.push(StructureEntity::new(
            kind,
            name,
            self.parent_stack.last().copied(),
            byte_span,
            to_byte_span(name_span),
            line_span,
            modifiers,
        ));
        Some(idx)
    }

    fn push_relation(
        &mut self,
        kind: RelationKind,
        source: Option<usize>,
        target: impl Into<String>,
        span: Span,
    ) {
        if self.capped.is_some() {
            return;
        }
        let target = target.into();
        if self.relations.len() >= self.limits.max_relations_per_file {
            self.capped = Some(format!(
                "file exceeded max_relations_per_file ({})",
                self.limits.max_relations_per_file
            ));
            return;
        }
        let next_bytes = self.relation_target_bytes.saturating_add(target.len());
        if next_bytes > MAX_FILE_RELATION_TARGET_BYTES {
            self.capped = Some(format!(
                "file relation targets exceeded per-file byte limit ({MAX_FILE_RELATION_TARGET_BYTES})"
            ));
            return;
        }
        self.relation_target_bytes = next_bytes;
        self.relations.push(StructureRelation::new(kind, source, target, to_byte_span(span)));
    }

    fn push_span_relation(&mut self, kind: RelationKind, source: Option<usize>, span: Span) {
        let target = self.slice_span(span).trim();
        if !target.is_empty() {
            self.push_relation(kind, source, target, span);
        }
    }

    fn property_key_name(&self, key: &PropertyKey<'_>, computed: bool) -> Option<(String, Span)> {
        if computed {
            let span = key.span();
            let raw = self.slice_span(span).trim();
            return (!raw.is_empty()).then(|| (format!("[{raw}]"), span));
        }
        match key {
            PropertyKey::StaticIdentifier(ident) => {
                Some((ident.name.as_str().to_owned(), ident.span))
            }
            PropertyKey::PrivateIdentifier(ident) => {
                Some((format!("#{}", ident.name.as_str()), ident.span))
            }
            PropertyKey::StringLiteral(lit) => Some((string_literal_text(lit), lit.span)),
            _ => {
                let span = key.span();
                let raw = self.slice_span(span).trim();
                (!raw.is_empty()).then(|| (raw.to_owned(), span))
            }
        }
    }

    fn enum_member_name(name: &TSEnumMemberName<'_>) -> Option<(String, Span)> {
        match name {
            TSEnumMemberName::Identifier(ident) => {
                Some((ident.name.as_str().to_owned(), ident.span))
            }
            TSEnumMemberName::String(lit) | TSEnumMemberName::ComputedString(lit) => {
                Some((string_literal_text(lit), lit.span))
            }
            TSEnumMemberName::ComputedTemplateString(tpl) => {
                let quasi = tpl.single_quasi()?;
                let text = quasi.as_str()?;
                Some((text.to_owned(), tpl.span))
            }
        }
    }

    fn visit_top_level_statement(&mut self, stmt: &Statement<'_>) {
        if self.capped.is_some() {
            return;
        }
        match stmt {
            Statement::VariableDeclaration(var_decl) => {
                self.handle_top_level_var_decl(var_decl, None);
            }
            Statement::ExportDeclaration(export_decl) => {
                if let Declaration::VariableDeclaration(var_decl) = &export_decl.declaration {
                    self.handle_top_level_var_decl(var_decl, Some(ExportModifier::Named));
                } else {
                    self.visit_export_declaration(export_decl);
                }
            }
            _ => self.visit_statement(stmt),
        }
    }

    fn handle_top_level_var_decl(
        &mut self,
        var_decl: &VariableDeclaration<'_>,
        export: Option<ExportModifier>,
    ) {
        let single_decl = var_decl.declarations.len() == 1;
        for declarator in &var_decl.declarations {
            if self.capped.is_some() {
                return;
            }
            let decl_span = if single_decl { var_decl.span } else { declarator.span };
            if let BindingPattern::BindingIdentifier(ident) = &declarator.id {
                if let Some(init) = &declarator.init {
                    match unwrap_ts_expr(init) {
                        Expression::ArrowFunctionExpression(arrow) => {
                            let mut modifiers = Vec::new();
                            push_export_modifiers(&mut modifiers, export);
                            if var_decl.declare {
                                modifiers.push("declare".to_owned());
                            }
                            if arrow.r#async {
                                modifiers.push("async".to_owned());
                            }
                            let Some(fn_idx) = self.push_entity(
                                EntityKind::Function,
                                ident.name.as_str(),
                                decl_span,
                                ident.span,
                                modifiers,
                            ) else {
                                return;
                            };
                            self.parent_stack.push(fn_idx);
                            self.visit_expression(init);
                            self.parent_stack.pop();
                            continue;
                        }
                        Expression::FunctionExpression(func) if func.id.is_none() => {
                            let mut modifiers = Vec::new();
                            push_export_modifiers(&mut modifiers, export);
                            if var_decl.declare {
                                modifiers.push("declare".to_owned());
                            }
                            if func.r#async {
                                modifiers.push("async".to_owned());
                            }
                            if func.generator {
                                modifiers.push("generator".to_owned());
                            }
                            let Some(fn_idx) = self.push_entity(
                                EntityKind::Function,
                                ident.name.as_str(),
                                decl_span,
                                ident.span,
                                modifiers,
                            ) else {
                                return;
                            };
                            self.parent_stack.push(fn_idx);
                            self.skip_function_spans.push(func.span);
                            self.visit_expression(init);
                            self.skip_function_spans.pop();
                            self.parent_stack.pop();
                            continue;
                        }
                        _ => {}
                    }
                }
                if var_decl.kind.is_const() {
                    let mut modifiers = Vec::new();
                    push_export_modifiers(&mut modifiers, export);
                    if var_decl.declare {
                        modifiers.push("declare".to_owned());
                    }
                    let Some(const_idx) = self.push_entity(
                        EntityKind::Constant,
                        ident.name.as_str(),
                        decl_span,
                        ident.span,
                        modifiers,
                    ) else {
                        return;
                    };
                    if let Some(init) = &declarator.init {
                        self.parent_stack.push(const_idx);
                        self.visit_expression(init);
                        self.parent_stack.pop();
                    }
                    continue;
                }
            }
            if let Some(init) = &declarator.init {
                self.visit_expression(init);
            }
        }
    }
}

impl<'a> Visit<'a> for JsTsVisitor<'_> {
    fn visit_program(&mut self, program: &Program<'a>) {
        for stmt in &program.body {
            if self.capped.is_some() {
                return;
            }
            self.visit_top_level_statement(stmt);
        }
    }

    fn visit_ts_module_block(&mut self, block: &TSModuleBlock<'a>) {
        for stmt in &block.body {
            if self.capped.is_some() {
                return;
            }
            self.visit_top_level_statement(stmt);
        }
    }

    fn visit_import_declaration(&mut self, decl: &ImportDeclaration<'a>) {
        if self.capped.is_some() {
            return;
        }
        self.push_relation(
            RelationKind::Imports,
            self.parent_stack.last().copied(),
            string_literal_text(&decl.source),
            decl.span,
        );
        if self.capped.is_none() {
            walk::walk_import_declaration(self, decl);
        }
    }

    fn visit_export_declaration(&mut self, decl: &ExportDeclaration<'a>) {
        if self.capped.is_some() {
            return;
        }
        let prev = self.pending_export.replace(ExportModifier::Named);
        walk::walk_export_declaration(self, decl);
        self.pending_export = prev;
    }

    fn visit_export_from_declaration(&mut self, decl: &ExportFromDeclaration<'a>) {
        if self.capped.is_some() {
            return;
        }
        self.push_relation(
            RelationKind::Imports,
            self.parent_stack.last().copied(),
            string_literal_text(&decl.source),
            decl.span,
        );
        if self.capped.is_none() {
            walk::walk_export_from_declaration(self, decl);
        }
    }

    fn visit_export_all_declaration(&mut self, decl: &ExportAllDeclaration<'a>) {
        if self.capped.is_some() {
            return;
        }
        self.push_relation(
            RelationKind::Imports,
            self.parent_stack.last().copied(),
            string_literal_text(&decl.source),
            decl.span,
        );
        if self.capped.is_none() {
            walk::walk_export_all_declaration(self, decl);
        }
    }

    fn visit_export_default_declaration(&mut self, decl: &ExportDefaultDeclaration<'a>) {
        if self.capped.is_some() {
            return;
        }
        let sets_export = matches!(
            decl.declaration,
            ExportDefaultDeclarationKind::FunctionDeclaration(_)
                | ExportDefaultDeclarationKind::ClassDeclaration(_)
                | ExportDefaultDeclarationKind::TSInterfaceDeclaration(_)
        );
        let prev = if sets_export {
            self.pending_export.replace(ExportModifier::Default)
        } else {
            self.pending_export.take()
        };
        walk::walk_export_default_declaration(self, decl);
        self.pending_export = prev;
    }

    fn visit_ts_namespace_declaration(&mut self, decl: &TSNamespaceDeclaration<'a>) {
        if self.capped.is_some() {
            return;
        }
        let export = self.pending_export.take();
        let mut modifiers = Vec::new();
        push_export_modifiers(&mut modifiers, export);
        if decl.declare {
            modifiers.push("declare".to_owned());
        }
        let Some(idx) = self.push_entity(
            EntityKind::Namespace,
            decl.id.name.as_str(),
            decl.span,
            decl.id.span,
            modifiers,
        ) else {
            return;
        };
        self.parent_stack.push(idx);
        walk::walk_ts_namespace_declaration(self, decl);
        self.parent_stack.pop();
    }

    fn visit_ts_external_module_declaration(&mut self, decl: &TSExternalModuleDeclaration<'a>) {
        if self.capped.is_some() {
            return;
        }
        let export = self.pending_export.take();
        let mut modifiers = Vec::new();
        push_export_modifiers(&mut modifiers, export);
        if decl.declare {
            modifiers.push("declare".to_owned());
        }
        let Some(idx) = self.push_entity(
            EntityKind::Namespace,
            string_literal_text(&decl.id),
            decl.span,
            decl.id.span,
            modifiers,
        ) else {
            return;
        };
        self.parent_stack.push(idx);
        walk::walk_ts_external_module_declaration(self, decl);
        self.parent_stack.pop();
    }

    fn visit_class(&mut self, class: &Class<'a>) {
        if self.capped.is_some() {
            return;
        }
        let export = self.pending_export.take();
        let mut pushed = false;
        if let Some(id) = &class.id {
            let mut modifiers = Vec::new();
            push_export_modifiers(&mut modifiers, export);
            if class.declare {
                modifiers.push("declare".to_owned());
            }
            if class.r#abstract {
                modifiers.push("abstract".to_owned());
            }
            let Some(class_idx) = self.push_entity(
                EntityKind::Class,
                id.name.as_str(),
                class.span,
                id.span,
                modifiers,
            ) else {
                return;
            };
            if let Some(heritage) = &class.heritage {
                self.push_span_relation(RelationKind::Inherits, Some(class_idx), heritage.span());
            }
            for imp in &class.implements {
                if self.capped.is_some() {
                    return;
                }
                self.push_span_relation(RelationKind::Implements, Some(class_idx), imp.span);
            }
            self.parent_stack.push(class_idx);
            pushed = true;
        }
        if self.capped.is_none() {
            walk::walk_class(self, class);
        }
        if pushed {
            self.parent_stack.pop();
        }
    }

    fn visit_method_definition(&mut self, method: &MethodDefinition<'a>) {
        if self.capped.is_some() {
            return;
        }
        let mut pushed = false;
        if let Some((name, name_span)) = self.property_key_name(&method.key, method.computed) {
            let kind = if method.kind == MethodDefinitionKind::Constructor {
                EntityKind::Constructor
            } else {
                EntityKind::Method
            };
            let mut modifiers = Vec::new();
            push_accessibility(&mut modifiers, method.accessibility);
            if method.r#static {
                modifiers.push("static".to_owned());
            }
            if method.r#type == MethodDefinitionType::TSAbstractMethodDefinition {
                modifiers.push("abstract".to_owned());
            }
            if method.r#override {
                modifiers.push("override".to_owned());
            }
            if method.value.r#async {
                modifiers.push("async".to_owned());
            }
            match method.kind {
                MethodDefinitionKind::Get => modifiers.push("get".to_owned()),
                MethodDefinitionKind::Set => modifiers.push("set".to_owned()),
                MethodDefinitionKind::Constructor | MethodDefinitionKind::Method => {}
            }
            if method.value.generator {
                modifiers.push("generator".to_owned());
            }
            let Some(idx) = self.push_entity(kind, name, method.span, name_span, modifiers) else {
                return;
            };
            self.parent_stack.push(idx);
            pushed = true;
        }
        self.skip_function_spans.push(method.value.span);
        walk::walk_method_definition(self, method);
        self.skip_function_spans.pop();
        if pushed {
            self.parent_stack.pop();
        }
    }

    fn visit_property_definition(&mut self, prop: &PropertyDefinition<'a>) {
        if self.capped.is_some() {
            return;
        }
        let mut pushed = false;
        if let Some((name, name_span)) = self.property_key_name(&prop.key, prop.computed) {
            let mut modifiers = Vec::new();
            if prop.declare {
                modifiers.push("declare".to_owned());
            }
            push_accessibility(&mut modifiers, prop.accessibility);
            if prop.r#static {
                modifiers.push("static".to_owned());
            }
            if prop.r#type == PropertyDefinitionType::TSAbstractPropertyDefinition {
                modifiers.push("abstract".to_owned());
            }
            if prop.r#override {
                modifiers.push("override".to_owned());
            }
            if prop.readonly {
                modifiers.push("readonly".to_owned());
            }
            let Some(idx) =
                self.push_entity(EntityKind::Field, name, prop.span, name_span, modifiers)
            else {
                return;
            };
            self.parent_stack.push(idx);
            pushed = true;
        }
        walk::walk_property_definition(self, prop);
        if pushed {
            self.parent_stack.pop();
        }
    }

    fn visit_accessor_property(&mut self, prop: &AccessorProperty<'a>) {
        if self.capped.is_some() {
            return;
        }
        let mut pushed = false;
        if let Some((name, name_span)) = self.property_key_name(&prop.key, prop.computed) {
            let mut modifiers = Vec::new();
            push_accessibility(&mut modifiers, prop.accessibility);
            if prop.r#static {
                modifiers.push("static".to_owned());
            }
            if prop.r#type == AccessorPropertyType::TSAbstractAccessorProperty {
                modifiers.push("abstract".to_owned());
            }
            if prop.r#override {
                modifiers.push("override".to_owned());
            }
            modifiers.push("accessor".to_owned());
            let Some(idx) =
                self.push_entity(EntityKind::Field, name, prop.span, name_span, modifiers)
            else {
                return;
            };
            self.parent_stack.push(idx);
            pushed = true;
        }
        walk::walk_accessor_property(self, prop);
        if pushed {
            self.parent_stack.pop();
        }
    }

    fn visit_ts_interface_declaration(&mut self, iface: &TSInterfaceDeclaration<'a>) {
        if self.capped.is_some() {
            return;
        }
        let export = self.pending_export.take();
        let mut modifiers = Vec::new();
        push_export_modifiers(&mut modifiers, export);
        if iface.declare {
            modifiers.push("declare".to_owned());
        }
        let Some(iface_idx) = self.push_entity(
            EntityKind::Interface,
            iface.id.name.as_str(),
            iface.span,
            iface.id.span,
            modifiers,
        ) else {
            return;
        };
        for heritage in &iface.extends {
            if self.capped.is_some() {
                return;
            }
            self.push_span_relation(RelationKind::Inherits, Some(iface_idx), heritage.span);
        }
        self.parent_stack.push(iface_idx);
        for sig in &iface.body.body {
            if self.capped.is_some() {
                break;
            }
            match sig {
                TSSignature::TSMethodSignature(method) => {
                    if let Some((name, name_span)) =
                        self.property_key_name(&method.key, method.computed)
                    {
                        let mut sig_mods = Vec::new();
                        match method.kind {
                            TSMethodSignatureKind::Get => sig_mods.push("get".to_owned()),
                            TSMethodSignatureKind::Set => sig_mods.push("set".to_owned()),
                            TSMethodSignatureKind::Method => {}
                        }
                        let _ = self.push_entity(
                            EntityKind::Method,
                            name,
                            method.span,
                            name_span,
                            sig_mods,
                        );
                    }
                }
                TSSignature::TSPropertySignature(prop) => {
                    if let Some((name, name_span)) =
                        self.property_key_name(&prop.key, prop.computed)
                    {
                        let mut sig_mods = Vec::new();
                        if prop.readonly {
                            sig_mods.push("readonly".to_owned());
                        }
                        let _ = self.push_entity(
                            EntityKind::Field,
                            name,
                            prop.span,
                            name_span,
                            sig_mods,
                        );
                    }
                }
                _ => {}
            }
        }
        self.parent_stack.pop();
    }

    fn visit_ts_enum_declaration(&mut self, decl: &TSEnumDeclaration<'a>) {
        if self.capped.is_some() {
            return;
        }
        let export = self.pending_export.take();
        let mut modifiers = Vec::new();
        push_export_modifiers(&mut modifiers, export);
        if decl.declare {
            modifiers.push("declare".to_owned());
        }
        if decl.r#const {
            modifiers.push("const".to_owned());
        }
        let Some(enum_idx) = self.push_entity(
            EntityKind::Enum,
            decl.id.name.as_str(),
            decl.span,
            decl.id.span,
            modifiers,
        ) else {
            return;
        };
        self.parent_stack.push(enum_idx);
        for member in &decl.body.members {
            if self.capped.is_some() {
                break;
            }
            if let Some((name, name_span)) = Self::enum_member_name(&member.id) {
                let _ =
                    self.push_entity(EntityKind::Field, name, member.span, name_span, Vec::new());
            }
        }
        self.parent_stack.pop();
    }

    fn visit_ts_type_alias_declaration(&mut self, decl: &TSTypeAliasDeclaration<'a>) {
        if self.capped.is_some() {
            return;
        }
        let export = self.pending_export.take();
        let mut modifiers = Vec::new();
        push_export_modifiers(&mut modifiers, export);
        if decl.declare {
            modifiers.push("declare".to_owned());
        }
        let _ = self.push_entity(
            EntityKind::TypeAlias,
            decl.id.name.as_str(),
            decl.span,
            decl.id.span,
            modifiers,
        );
    }

    fn enter_node(&mut self, kind: AstKind<'a>) {
        if let AstKind::Function(func) = kind {
            if self.capped.is_some() {
                self.function_pushed_parent.push(false);
                return;
            }
            let export = self.pending_export.take();
            let is_skipped = self.skip_function_spans.last() == Some(&func.span);
            if let Some(id) = func.id.as_ref().filter(|_| !is_skipped) {
                let mut modifiers = Vec::new();
                push_export_modifiers(&mut modifiers, export);
                if func.declare {
                    modifiers.push("declare".to_owned());
                }
                if func.r#async {
                    modifiers.push("async".to_owned());
                }
                if func.generator {
                    modifiers.push("generator".to_owned());
                }
                if let Some(idx) = self.push_entity(
                    EntityKind::Function,
                    id.name.as_str(),
                    func.span,
                    id.span,
                    modifiers,
                ) {
                    self.parent_stack.push(idx);
                    self.function_pushed_parent.push(true);
                } else {
                    self.function_pushed_parent.push(false);
                }
            } else {
                self.function_pushed_parent.push(false);
            }
        }
    }

    fn leave_node(&mut self, kind: AstKind<'a>) {
        if matches!(kind, AstKind::Function(_)) && self.function_pushed_parent.pop() == Some(true) {
            self.parent_stack.pop();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::LineSpan;
    use super::*;

    fn extract_admitted(language: StructureLanguage, src: &str) -> FileStructure {
        let outcome = JsTsExtractor.extract(language, src.as_bytes(), &ExtractionLimits::default());
        let FileOutcome::Admitted(structure) = outcome else {
            panic!("expected Admitted for {language}, got {outcome:?}");
        };
        structure
    }

    fn find_entity<'a>(
        structure: &'a FileStructure,
        kind: EntityKind,
        name: &str,
    ) -> (usize, &'a StructureEntity) {
        let Some(found) = structure
            .entities
            .iter()
            .enumerate()
            .find(|(_, entity)| entity.kind == kind && entity.name == name)
        else {
            panic!(
                "missing entity ({kind}, {name:?}) in {:?}",
                structure
                    .entities
                    .iter()
                    .map(|e| (e.kind, e.name.as_str(), e.parent))
                    .collect::<Vec<_>>()
            );
        };
        found
    }

    #[test]
    fn javascript_extracts_classes_functions_arrows_consts_and_imports() {
        let src = r#"import defaultMod, { helper } from "./dep.js";
export { reexported } from "./other.js";
export * from "./all.js";

export const ANSWER = 42;
let mutableVar = 1;
var legacyVar = 2;

export const compute = async (x) => {
    const localTemp = x + 1;
    function innerFromArrow() {
        return localTemp;
    }
    return innerFromArrow();
};

const anonFn = function() {
    function nestedInAnon() {}
    return nestedInAnon;
};

export default function entry(a) {
    return a;
}

export class Service extends BaseService {
    static version = "1.0";
    #secret = 7;

    constructor(cfg) {
        super(cfg);
    }

    async fetch(id) {
        function parse() {
            return id;
        }
        return parse();
    }
}

const Alias = class NamedExpr {
    ping() {}
};
"#;
        let file = extract_admitted(StructureLanguage::JavaScript, src);
        assert_eq!(file.language, StructureLanguage::JavaScript);

        // Imports and re-exports.
        let imports: Vec<&str> = file
            .relations
            .iter()
            .filter(|r| r.kind == RelationKind::Imports && r.source.is_none())
            .map(|r| r.target.as_str())
            .collect();
        assert_eq!(imports, vec!["./dep.js", "./other.js", "./all.js"]);

        // Top-level const emitted, non-const scalars and local const omitted.
        let (_, answer) = find_entity(&file, EntityKind::Constant, "ANSWER");
        assert_eq!(answer.parent, None);
        assert_eq!(answer.modifiers, vec!["export"]);
        assert_eq!(&src[answer.name_span.start..answer.name_span.end], "ANSWER");
        assert_eq!(answer.line_span, LineSpan::new(5, 5));
        assert!(!file.entities.iter().any(|e| e.name == "mutableVar"));
        assert!(!file.entities.iter().any(|e| e.name == "legacyVar"));
        assert!(!file.entities.iter().any(|e| e.name == "localTemp"));

        // Arrow function with nested function.
        let (compute_idx, compute) = find_entity(&file, EntityKind::Function, "compute");
        assert_eq!(compute.parent, None);
        assert_eq!(compute.modifiers, vec!["export", "async"]);
        let (_, inner_arrow) = find_entity(&file, EntityKind::Function, "innerFromArrow");
        assert_eq!(inner_arrow.parent, Some(compute_idx));
        assert_eq!(inner_arrow.modifiers, Vec::<String>::new());

        // Unnamed function expression bound to const.
        let (anon_idx, anon_fn) = find_entity(&file, EntityKind::Function, "anonFn");
        assert_eq!(anon_fn.parent, None);
        let (_, nested_anon) = find_entity(&file, EntityKind::Function, "nestedInAnon");
        assert_eq!(nested_anon.parent, Some(anon_idx));

        // Default exported function.
        let (_, entry) = find_entity(&file, EntityKind::Function, "entry");
        assert_eq!(entry.modifiers, vec!["export", "default"]);

        // Class, heritage, fields, constructor, method, and nested function inside method.
        let (service_idx, service) = find_entity(&file, EntityKind::Class, "Service");
        assert_eq!(service.parent, None);
        assert_eq!(service.modifiers, vec!["export"]);
        assert_eq!(&src[service.name_span.start..service.name_span.end], "Service");

        let inherits: Vec<&str> = file
            .relations
            .iter()
            .filter(|r| r.kind == RelationKind::Inherits && r.source == Some(service_idx))
            .map(|r| r.target.as_str())
            .collect();
        assert_eq!(inherits, vec!["BaseService"]);

        let (_, version) = find_entity(&file, EntityKind::Field, "version");
        assert_eq!(version.parent, Some(service_idx));
        assert_eq!(version.modifiers, vec!["static"]);

        let (_, secret) = find_entity(&file, EntityKind::Field, "#secret");
        assert_eq!(secret.parent, Some(service_idx));

        let (_, ctor) = find_entity(&file, EntityKind::Constructor, "constructor");
        assert_eq!(ctor.parent, Some(service_idx));

        let (fetch_idx, fetch) = find_entity(&file, EntityKind::Method, "fetch");
        assert_eq!(fetch.parent, Some(service_idx));
        assert_eq!(fetch.modifiers, vec!["async"]);
        // Method must not be double-emitted as a Function.
        assert!(!file.entities.iter().any(|e| e.kind == EntityKind::Function && e.name == "fetch"));

        let (_, parse_fn) = find_entity(&file, EntityKind::Function, "parse");
        assert_eq!(parse_fn.parent, Some(fetch_idx));

        // Named class expression inside const binding.
        let (alias_idx, _) = find_entity(&file, EntityKind::Constant, "Alias");
        let (named_cls_idx, named_cls) = find_entity(&file, EntityKind::Class, "NamedExpr");
        assert_eq!(named_cls.parent, Some(alias_idx));
        let (_, ping) = find_entity(&file, EntityKind::Method, "ping");
        assert_eq!(ping.parent, Some(named_cls_idx));
    }

    #[test]
    fn jsx_extracts_components_and_class_heritage() {
        let src = r#"import React from "react";

export const Card = ({ title }) => (
    <section>
        <h2>{title}</h2>
    </section>
);

export function Header() {
    return <header><Card title="hi" /></header>;
}

export class Panel extends React.Component {
    render() {
        return <div />;
    }
}
"#;
        let file = extract_admitted(StructureLanguage::Jsx, src);
        assert_eq!(file.language, StructureLanguage::Jsx);

        let (_, card) = find_entity(&file, EntityKind::Function, "Card");
        assert_eq!(card.modifiers, vec!["export"]);
        let (_, header) = find_entity(&file, EntityKind::Function, "Header");
        assert_eq!(header.modifiers, vec!["export"]);
        let (panel_idx, _) = find_entity(&file, EntityKind::Class, "Panel");
        let (_, render) = find_entity(&file, EntityKind::Method, "render");
        assert_eq!(render.parent, Some(panel_idx));

        assert!(file.relations.iter().any(|r| {
            r.kind == RelationKind::Inherits
                && r.source == Some(panel_idx)
                && r.target == "React.Component"
        }));
    }

    #[test]
    fn typescript_extracts_namespaces_interfaces_enums_aliases_and_class_clauses() {
        let src = r#"import type { Disposable } from "./lifecycle";
export type { PublicId } from "./ids";

export type UserId = string | number;

export interface BaseEntity {
    readonly id: UserId;
    nested: { ignoredProp: number };
    describe(): string;
}

export interface NamedEntity extends BaseEntity {
    name: string;
}

export const enum Status {
    Active = "active",
    "Paused" = "paused",
}

export namespace Domain.Users {
    export const DEFAULT_ROLE = "member";

    export abstract class Account extends BaseAccount implements NamedEntity, Disposable {
        public readonly id: UserId;
        private accessor state: Status = Status.Active;

        constructor(id: UserId) {
            super();
            this.id = id;
        }

        abstract dispose(): void;
        describe(): string {
            return String(this.id);
        }
    }
}

declare const BUILD_TAG: string;
declare function bootstrap(): void;
"#;
        let file = extract_admitted(StructureLanguage::TypeScript, src);
        assert_eq!(file.language, StructureLanguage::TypeScript);

        let imports: Vec<&str> = file
            .relations
            .iter()
            .filter(|r| r.kind == RelationKind::Imports)
            .map(|r| r.target.as_str())
            .collect();
        assert_eq!(imports, vec!["./lifecycle", "./ids"]);

        let (_, alias) = find_entity(&file, EntityKind::TypeAlias, "UserId");
        assert_eq!(alias.modifiers, vec!["export"]);

        // Interface & members (and anonymous type literal property ignored).
        let (base_idx, base) = find_entity(&file, EntityKind::Interface, "BaseEntity");
        assert_eq!(base.modifiers, vec!["export"]);
        let (_, id_field) = find_entity(&file, EntityKind::Field, "id");
        assert_eq!(id_field.parent, Some(base_idx));
        assert_eq!(id_field.modifiers, vec!["readonly"]);
        let (_, desc_sig) = find_entity(&file, EntityKind::Method, "describe");
        assert_eq!(desc_sig.parent, Some(base_idx));
        assert!(!file.entities.iter().any(|e| e.name == "ignoredProp"));

        let (named_idx, _) = find_entity(&file, EntityKind::Interface, "NamedEntity");
        assert!(file.relations.iter().any(|r| {
            r.kind == RelationKind::Inherits
                && r.source == Some(named_idx)
                && r.target == "BaseEntity"
        }));

        // Enum & members.
        let (status_idx, status) = find_entity(&file, EntityKind::Enum, "Status");
        assert_eq!(status.modifiers, vec!["export", "const"]);
        let (_, active) = find_entity(&file, EntityKind::Field, "Active");
        assert_eq!(active.parent, Some(status_idx));
        let (_, paused) = find_entity(&file, EntityKind::Field, "Paused");
        assert_eq!(paused.parent, Some(status_idx));

        // Nested dotted namespace and its members.
        let (domain_idx, domain) = find_entity(&file, EntityKind::Namespace, "Domain");
        assert_eq!(domain.parent, None);
        assert_eq!(domain.modifiers, vec!["export"]);
        let (users_idx, users) = find_entity(&file, EntityKind::Namespace, "Users");
        assert_eq!(users.parent, Some(domain_idx));

        let (_, role) = find_entity(&file, EntityKind::Constant, "DEFAULT_ROLE");
        assert_eq!(role.parent, Some(users_idx));
        assert_eq!(role.modifiers, vec!["export"]);

        let (acct_idx, acct) = find_entity(&file, EntityKind::Class, "Account");
        assert_eq!(acct.parent, Some(users_idx));
        assert_eq!(acct.modifiers, vec!["export", "abstract"]);

        let inherits: Vec<&str> = file
            .relations
            .iter()
            .filter(|r| r.kind == RelationKind::Inherits && r.source == Some(acct_idx))
            .map(|r| r.target.as_str())
            .collect();
        assert_eq!(inherits, vec!["BaseAccount"]);

        let implements: Vec<&str> = file
            .relations
            .iter()
            .filter(|r| r.kind == RelationKind::Implements && r.source == Some(acct_idx))
            .map(|r| r.target.as_str())
            .collect();
        assert_eq!(implements, vec!["NamedEntity", "Disposable"]);

        let (_, state_field) = find_entity(&file, EntityKind::Field, "state");
        assert_eq!(state_field.parent, Some(acct_idx));
        assert_eq!(state_field.modifiers, vec!["private", "accessor"]);

        let (_, dispose) = find_entity(&file, EntityKind::Method, "dispose");
        assert_eq!(dispose.parent, Some(acct_idx));
        assert_eq!(dispose.modifiers, vec!["abstract"]);

        // Ambient declarations.
        let (_, tag) = find_entity(&file, EntityKind::Constant, "BUILD_TAG");
        assert_eq!(tag.modifiers, vec!["declare"]);
        let (_, boot) = find_entity(&file, EntityKind::Function, "bootstrap");
        assert_eq!(boot.modifiers, vec!["declare"]);
    }

    #[test]
    fn tsx_extracts_typed_components_without_leaking_param_type_literals() {
        let src = r#"import React from "react";

interface ButtonProps {
    label: string;
}

export const Button: React.FC<ButtonProps> = ({ label }) => <button>{label}</button>;

export function List<T>({ items }: { items: T[] }) {
    return <ul>{items.length}</ul>;
}
"#;
        let file = extract_admitted(StructureLanguage::Tsx, src);
        assert_eq!(file.language, StructureLanguage::Tsx);

        let (props_idx, _) = find_entity(&file, EntityKind::Interface, "ButtonProps");
        let (_, label) = find_entity(&file, EntityKind::Field, "label");
        assert_eq!(label.parent, Some(props_idx));

        let (_, button) = find_entity(&file, EntityKind::Function, "Button");
        assert_eq!(button.modifiers, vec!["export"]);

        let (_, list) = find_entity(&file, EntityKind::Function, "List");
        assert_eq!(list.modifiers, vec!["export"]);
        assert!(!file.entities.iter().any(|e| e.name == "items"));
    }

    #[test]
    fn rejects_non_utf8_parse_errors_and_enforces_limits() {
        let limits = ExtractionLimits::default();

        // Non-UTF-8 -> Unsupported.
        let invalid_utf8 = [0xff, 0xfe, b'a'];
        let outcome = JsTsExtractor.extract(StructureLanguage::JavaScript, &invalid_utf8, &limits);
        assert!(matches!(outcome, FileOutcome::Unsupported(_)));

        // Syntax error -> ParseError.
        let broken = b"export class {";
        let outcome = JsTsExtractor.extract(StructureLanguage::TypeScript, broken, &limits);
        assert!(matches!(outcome, FileOutcome::ParseError(_)));

        // Entity cap -> Capped.
        let many_entities = b"const A = 1;\nconst B = 2;\nconst C = 3;\n";
        let tight_entities = limits.with_per_file_limits(2, 100);
        let outcome =
            JsTsExtractor.extract(StructureLanguage::JavaScript, many_entities, &tight_entities);
        assert!(matches!(outcome, FileOutcome::Capped(_)));

        // Relation cap -> Capped.
        let many_imports = b"import 'a';\nimport 'b';\nimport 'c';\n";
        let tight_relations = limits.with_per_file_limits(100, 2);
        let outcome =
            JsTsExtractor.extract(StructureLanguage::JavaScript, many_imports, &tight_relations);
        assert!(matches!(outcome, FileOutcome::Capped(_)));

        // File size cap -> Capped.
        let tight_bytes = limits.with_max_file_bytes(4);
        let outcome =
            JsTsExtractor.extract(StructureLanguage::JavaScript, b"const X = 1;", &tight_bytes);
        assert!(matches!(outcome, FileOutcome::Capped(_)));

        // Unhandled language -> Inapplicable.
        let outcome = JsTsExtractor.extract(StructureLanguage::Rust, b"fn main() {}", &limits);
        assert_eq!(outcome, FileOutcome::Inapplicable);
    }

    #[test]
    fn ambient_module_imports_attach_to_enclosing_namespace() {
        let src = r#"declare module "virtual:pkg" {
    import type { Foo } from "./foo";
    export * from "./bar";
}
"#;
        let file = extract_admitted(StructureLanguage::TypeScript, src);
        let (ns_idx, _) = find_entity(&file, EntityKind::Namespace, "virtual:pkg");
        assert_eq!(file.relations.len(), 2);
        assert_eq!(file.relations[0].source, Some(ns_idx));
        assert_eq!(file.relations[0].target, "./foo");
        assert_eq!(file.relations[1].source, Some(ns_idx));
        assert_eq!(file.relations[1].target, "./bar");
    }

    #[test]
    fn typescript_declaration_file_ambient_items_parse_cleanly() {
        let dts = "\
export const VERSION: string;
export function init(path: string): boolean;
export class Engine {
    run(limit: number): void;
}
";
        let file = extract_admitted(StructureLanguage::TypeScript, dts);
        let _ = find_entity(&file, EntityKind::Constant, "VERSION");
        let _ = find_entity(&file, EntityKind::Function, "init");
        let (engine_idx, _) = find_entity(&file, EntityKind::Class, "Engine");
        let (_, run) = find_entity(&file, EntityKind::Method, "run");
        assert_eq!(run.parent, Some(engine_idx));

        // Broken syntax still fails under both ts() and d_ts().
        let broken = JsTsExtractor.extract(
            StructureLanguage::TypeScript,
            b"export const x = ;",
            &ExtractionLimits::default(),
        );
        assert!(matches!(broken, FileOutcome::ParseError(_)), "got {broken:?}");
    }

    #[test]
    fn caps_deeply_nested_expressions_before_parsing() {
        let nested = format!("const x = {}1{};\n", "(".repeat(600), ")".repeat(600));
        let outcome = JsTsExtractor.extract(
            StructureLanguage::JavaScript,
            nested.as_bytes(),
            &ExtractionLimits::default(),
        );
        assert!(matches!(outcome, FileOutcome::Capped(_)), "got {outcome:?}");
    }
}
