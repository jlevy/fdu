//! Authored class-base references and their lexical lookup classes.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};

use ruff_python_ast::token::{TokenKind, Tokens};
use ruff_python_ast::visitor::{self, Visitor};
use ruff_python_ast::{
    Alias, Comprehension, ExceptHandler, Expr, ExprContext, ExprName, Identifier, Parameters,
    Pattern, Stmt, TypeParam, TypeParams,
};
use ruff_text_size::Ranged;
use serde::Serialize;

#[derive(Debug, PartialEq, Serialize)]
pub(super) struct BaseLookup<'source> {
    class_name: String,
    base_ordinal: usize,
    span: (u32, u32),
    text: &'source str,
    #[serde(flatten)]
    reference: BaseReference,
    #[serde(skip)]
    class_start: Option<u32>,
}

#[derive(Debug, PartialEq, Serialize)]
struct CompoundBase {
    kind: &'static str,
    segments: Vec<String>,
    root_span: (u32, u32),
    type_arguments_span: Option<(u32, u32)>,
}

#[derive(Debug, PartialEq, Serialize)]
struct BaseReference {
    name: Option<String>,
    lookup: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    compound: Option<CompoundBase>,
}

fn dotted_receiver(mut expression: &Expr) -> Option<(&ExprName, Vec<String>)> {
    let mut segments = Vec::new();
    while let Expr::Attribute(attribute) = expression {
        segments.push(attribute.attr.as_str().to_owned());
        expression = &attribute.value;
    }
    let Expr::Name(root) = expression else {
        return None;
    };
    segments.push(root.id.as_str().to_owned());
    segments.reverse();
    Some((root, segments))
}

#[derive(Default)]
struct Names<'ast> {
    locals: BTreeSet<&'ast str>,
    globals: BTreeSet<&'ast str>,
    nonlocals: BTreeSet<&'ast str>,
    module_writes: Option<BTreeMap<&'ast str, usize>>,
    wildcard_import: bool,
}

impl<'ast> Names<'ast> {
    fn add(&mut self, name: &'ast Identifier) {
        self.note_binding(name.as_str());
    }

    fn note_binding(&mut self, name: &'ast str) {
        self.locals.insert(name);
        if let Some(writes) = &mut self.module_writes {
            *writes.entry(name).or_default() += 1;
        }
    }

    fn parameters(&mut self, parameters: &'ast Parameters) {
        for parameter in parameters.iter_non_variadic_params() {
            self.add(&parameter.parameter.name);
        }
        for parameter in
            [parameters.vararg.as_deref(), parameters.kwarg.as_deref()].into_iter().flatten()
        {
            self.add(&parameter.name);
        }
    }

    fn annotations(&mut self, parameters: &'ast Parameters) {
        for parameter in parameters
            .iter_non_variadic_params()
            .map(|parameter| &parameter.parameter)
            .chain(parameters.vararg.as_deref())
            .chain(parameters.kwarg.as_deref())
        {
            if let Some(annotation) = &parameter.annotation {
                self.visit_annotation(annotation);
            }
        }
    }

    fn defaults(&mut self, parameters: &'ast Parameters) {
        for parameter in parameters.iter_non_variadic_params() {
            if let Some(default) = &parameter.default {
                self.visit_expr(default);
            }
        }
    }

    fn type_parameters(&mut self, parameters: &'ast TypeParams) {
        for parameter in &parameters.type_params {
            match parameter {
                TypeParam::TypeVar(parameter) => self.add(&parameter.name),
                TypeParam::TypeVarTuple(parameter) => self.add(&parameter.name),
                TypeParam::ParamSpec(parameter) => self.add(&parameter.name),
            }
        }
    }
}

impl<'ast> Visitor<'ast> for Names<'ast> {
    fn visit_stmt(&mut self, statement: &'ast Stmt) {
        match statement {
            Stmt::FunctionDef(definition) => {
                self.add(&definition.name);
                for decorator in &definition.decorator_list {
                    self.visit_decorator(decorator);
                }
                self.defaults(&definition.parameters);
                if definition.type_params.is_none() {
                    // A regular definition evaluates its annotations in this scope.
                    // Assignment expressions there bind names before any future read.
                    self.annotations(&definition.parameters);
                    if let Some(returns) = &definition.returns {
                        self.visit_annotation(returns);
                    }
                }
            }
            Stmt::ClassDef(definition) => {
                self.add(&definition.name);
                for decorator in &definition.decorator_list {
                    self.visit_decorator(decorator);
                }
                if let Some(arguments) = &definition.arguments
                    && definition.type_params.is_none()
                {
                    self.visit_arguments(arguments);
                }
            }
            Stmt::Global(declaration) => {
                self.globals.extend(declaration.names.iter().map(Identifier::as_str));
            }
            Stmt::Nonlocal(declaration) => {
                self.nonlocals.extend(declaration.names.iter().map(Identifier::as_str));
            }
            Stmt::TypeAlias(alias) => self.visit_expr(&alias.name),
            _ => visitor::walk_stmt(self, statement),
        }
    }

    fn visit_expr(&mut self, expression: &'ast Expr) {
        match expression {
            Expr::Name(name) if matches!(name.ctx, ExprContext::Store | ExprContext::Del) => {
                self.note_binding(name.id.as_str());
            }
            Expr::Lambda(lambda) => {
                if let Some(parameters) = &lambda.parameters {
                    self.defaults(parameters);
                }
            }
            _ => visitor::walk_expr(self, expression),
        }
    }

    fn visit_comprehension(&mut self, comprehension: &'ast Comprehension) {
        // Iteration targets are local to the comprehension. Assignment expressions in
        // its enclosing iterable, filters, or result bind the containing Python scope.
        self.visit_expr(&comprehension.iter);
        for condition in &comprehension.ifs {
            self.visit_expr(condition);
        }
    }

    fn visit_alias(&mut self, alias: &'ast Alias) {
        let name = alias.asname.as_ref().unwrap_or(&alias.name).as_str();
        if name == "*" {
            self.wildcard_import = true;
        } else {
            let binding = name.split('.').next().expect("import identifier");
            self.note_binding(binding);
        }
    }

    fn visit_except_handler(&mut self, handler: &'ast ExceptHandler) {
        let ExceptHandler::ExceptHandler(handler) = handler;
        if let Some(name) = &handler.name {
            self.add(name);
        }
        if let Some(expression) = &handler.type_ {
            self.visit_expr(expression);
        }
        self.visit_body(&handler.body);
    }

    fn visit_pattern(&mut self, pattern: &'ast Pattern) {
        let capture = match pattern {
            Pattern::MatchAs(pattern) => pattern.name.as_ref(),
            Pattern::MatchStar(pattern) => pattern.name.as_ref(),
            Pattern::MatchMapping(pattern) => pattern.rest.as_ref(),
            _ => None,
        };
        if let Some(name) = capture {
            self.add(name);
        }
        visitor::walk_pattern(self, pattern);
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ScopeKind {
    Module,
    Function,
    Class,
    Generic,
}

struct Scope<'ast> {
    kind: ScopeKind,
    private: Option<&'ast str>,
    names: Names<'ast>,
}

impl Scope<'_> {
    fn contains(&self, names: &BTreeSet<&str>, name: &str) -> bool {
        if self.private.is_none() || !name.starts_with('_') {
            return names.contains(name);
        }
        names.iter().any(|binding| mangle(self.private, binding) == name)
    }
}

fn mangle<'name>(private: Option<&str>, name: &'name str) -> Cow<'name, str> {
    if let Some(class) = private
        && name.starts_with("__")
        && !name.ends_with("__")
        && !name.contains('.')
    {
        let class = class.trim_start_matches('_');
        if !class.is_empty() {
            return Cow::Owned(format!("_{class}{name}"));
        }
    }
    Cow::Borrowed(name)
}

fn enclosed(scopes: &[Scope<'_>], name: &str) -> bool {
    for scope in scopes.iter().rev() {
        match scope.kind {
            ScopeKind::Module => return false,
            ScopeKind::Class => {
                if name == "__class__" {
                    return true;
                }
            }
            ScopeKind::Function | ScopeKind::Generic => {
                if scope.contains(&scope.names.globals, name) {
                    return false;
                }
                if !scope.contains(&scope.names.nonlocals, name)
                    && scope.contains(&scope.names.locals, name)
                {
                    return true;
                }
            }
        }
    }
    false
}

fn lookup(scopes: &[Scope<'_>], name: &str) -> &'static str {
    let (scope, outer) = scopes.split_last().expect("module scope");
    if scope.kind == ScopeKind::Module {
        return "module_lookup";
    }
    if scope.kind == ScopeKind::Generic {
        if scope.contains(&scope.names.locals, &mangle(scope.private, name)) {
            return "local_slot";
        }
        if let Some(parent) = outer.last().filter(|parent| parent.kind == ScopeKind::Class) {
            if parent.contains(&parent.names.globals, name) {
                return "global_lookup";
            }
            // A class-local binding masks an outer function's cell in a child
            // annotation scope, while an explicit nonlocal follows that cell.
            if parent.contains(&parent.names.locals, name)
                && !parent.contains(&parent.names.nonlocals, name)
            {
                return "namespace_or_global";
            }
            return if enclosed(outer, name) { "namespace_or_cell" } else { "namespace_or_global" };
        }
        return if enclosed(outer, name) { "enclosing_slot" } else { "global_lookup" };
    }

    let name = mangle(scope.private, name);
    if scope.contains(&scope.names.globals, &name) {
        return "global_lookup";
    }
    let local = scope.contains(&scope.names.locals, &name)
        && !scope.contains(&scope.names.nonlocals, &name);
    let captured = !local && enclosed(outer, &name);
    match (scope.kind, local, captured) {
        (ScopeKind::Class, _, true) => "namespace_or_cell",
        (ScopeKind::Class, _, false) => "namespace_lookup",
        (ScopeKind::Function, true, _) => "local_slot",
        (ScopeKind::Function, false, true) => "enclosing_slot",
        (ScopeKind::Function, false, false) => "global_lookup",
        _ => unreachable!("module and generic scopes are handled above"),
    }
}

struct Collector<'ast, 'source> {
    source: &'source str,
    tokens: &'ast Tokens,
    scopes: Vec<Scope<'ast>>,
    records: Vec<BaseLookup<'source>>,
    include_class_start: bool,
    error: Option<&'static str>,
}

impl<'ast, 'source> Collector<'ast, 'source> {
    fn walk_scope(
        &mut self,
        kind: ScopeKind,
        private: Option<&'ast str>,
        body: &'ast [Stmt],
        parameters: Option<&'ast Parameters>,
    ) {
        let mut names = Names::default();
        if let Some(parameters) = parameters {
            names.parameters(parameters);
        }
        names.visit_body(body);
        self.scopes.push(Scope { kind, private, names });
        self.visit_body(body);
        self.scopes.pop();
    }

    fn push_generics(&mut self, parameters: &'ast TypeParams, private: Option<&'ast str>) {
        let mut names = Names::default();
        names.type_parameters(parameters);
        self.scopes.push(Scope { kind: ScopeKind::Generic, private, names });
    }

    fn record_base(
        &mut self,
        class_name: &str,
        class_start: Option<u32>,
        base: &Expr,
        ordinal: usize,
    ) {
        let range = base.range();
        let start = range.start().to_u32();
        let end = range.end().to_u32();
        let Some(text) = self.source.get(start as usize..end as usize) else {
            self.error = Some("base range lies outside the original source");
            return;
        };
        let reference = match self.reference(base) {
            Ok(reference) => reference,
            Err(error) => {
                self.error = Some(error);
                return;
            }
        };
        self.records.push(BaseLookup {
            class_name: class_name.to_owned(),
            base_ordinal: ordinal,
            span: (start, end),
            text,
            reference,
            class_start,
        });
    }

    fn reference(&self, base: &Expr) -> Result<BaseReference, &'static str> {
        if let Expr::Name(name) = base {
            let name = name.id.as_str();
            return Ok(BaseReference {
                name: Some(name.to_owned()),
                lookup: lookup(&self.scopes, name),
                compound: None,
            });
        }
        let receiver = match base {
            Expr::Subscript(subscription) => &*subscription.value,
            _ => base,
        };
        let Some((root, segments)) = dotted_receiver(receiver) else {
            return Ok(BaseReference {
                name: None,
                lookup: "unsupported_expression",
                compound: None,
            });
        };
        let (kind, type_arguments_span) = if let Expr::Subscript(subscription) = base {
            // The first opening bracket after the AST receiver is the operator.
            // Tokens exclude brackets that occur inside comments.
            let opening = self
                .tokens
                .after(receiver.range().end())
                .iter()
                .take_while(|token| token.range().end() <= subscription.range.end())
                .find(|token| token.kind() == TokenKind::Lsqb)
                .ok_or("subscript opening is outside its AST span")?;
            (
                "subscript",
                Some((opening.range().start().to_u32(), subscription.range.end().to_u32())),
            )
        } else {
            ("attribute", None)
        };
        let compound = CompoundBase {
            kind,
            segments,
            root_span: (root.range.start().to_u32(), root.range.end().to_u32()),
            type_arguments_span,
        };
        Ok(BaseReference {
            name: None,
            lookup: lookup(&self.scopes, root.id.as_str()),
            compound: Some(compound),
        })
    }
}

impl<'ast> Visitor<'ast> for Collector<'ast, '_> {
    fn visit_stmt(&mut self, statement: &'ast Stmt) {
        if self.error.is_some() {
            return;
        }
        match statement {
            Stmt::ClassDef(definition) => {
                let private = Some(definition.name.as_str());
                let class_start = if self.include_class_start {
                    let Some(start) = class_keyword(self.tokens, &definition.name) else {
                        self.error = Some("no class keyword before the declaration name");
                        return;
                    };
                    Some(start)
                } else {
                    None
                };
                if let Some(parameters) = &definition.type_params {
                    self.push_generics(parameters, private);
                }
                if let Some(arguments) = &definition.arguments {
                    for (ordinal, base) in arguments.args.iter().enumerate() {
                        self.record_base(definition.name.as_str(), class_start, base, ordinal);
                    }
                }
                self.walk_scope(ScopeKind::Class, private, &definition.body, None);
                if definition.type_params.is_some() {
                    self.scopes.pop();
                }
            }
            Stmt::FunctionDef(definition) => {
                let private = self.scopes.last().and_then(|scope| scope.private);
                if let Some(parameters) = &definition.type_params {
                    self.push_generics(parameters, private);
                }
                self.walk_scope(
                    ScopeKind::Function,
                    private,
                    &definition.body,
                    Some(&definition.parameters),
                );
                if definition.type_params.is_some() {
                    self.scopes.pop();
                }
            }
            _ => visitor::walk_stmt(self, statement),
        }
    }
}

pub(super) fn collect<'source>(
    source: &'source str,
    body: &[Stmt],
    tokens: &Tokens,
) -> Result<Vec<BaseLookup<'source>>, &'static str> {
    collect_base_lookups(source, body, tokens, false)
}

fn collect_base_lookups<'source>(
    source: &'source str,
    body: &[Stmt],
    tokens: &Tokens,
    include_class_start: bool,
) -> Result<Vec<BaseLookup<'source>>, &'static str> {
    let mut collector = Collector {
        source,
        tokens,
        scopes: Vec::new(),
        records: Vec::new(),
        include_class_start,
        error: None,
    };
    collector.walk_scope(ScopeKind::Module, None, body, None);
    if let Some(error) = collector.error {
        return Err(error);
    }
    collector.records.sort_unstable_by_key(|record| record.span.0);
    Ok(collector.records)
}

fn class_keyword(tokens: &Tokens, name: &Identifier) -> Option<u32> {
    tokens
        .before(name.range().start())
        .iter()
        .rev()
        .find(|token| token.kind() == TokenKind::Class)
        .map(|token| token.range().start().to_u32())
}

#[derive(Default)]
struct ExplicitGlobals<'ast> {
    private: Option<&'ast str>,
    names: BTreeSet<Cow<'ast, str>>,
}

impl<'ast> Visitor<'ast> for ExplicitGlobals<'ast> {
    fn visit_stmt(&mut self, statement: &'ast Stmt) {
        match statement {
            Stmt::Global(declaration) => self
                .names
                .extend(declaration.names.iter().map(|name| mangle(self.private, name.as_str()))),
            Stmt::ClassDef(definition) => {
                let outer = self.private.replace(definition.name.as_str());
                self.visit_body(&definition.body);
                self.private = outer;
            }
            _ => visitor::walk_stmt(self, statement),
        }
    }
}

struct ModuleBindings<'ast> {
    writes: BTreeMap<&'ast str, usize>,
    globals: ExplicitGlobals<'ast>,
    wildcard_import: bool,
    classes: BTreeMap<&'ast str, u32>,
    direct_owners: BTreeSet<u32>,
}

impl<'ast> ModuleBindings<'ast> {
    fn collect(body: &'ast [Stmt], tokens: &Tokens) -> Result<Self, &'static str> {
        let mut names = Names { module_writes: Some(BTreeMap::new()), ..Names::default() };
        names.visit_body(body);
        let writes = names.module_writes.expect("module write collection enabled");
        let mut globals = ExplicitGlobals::default();
        globals.visit_body(body);
        let mut classes = BTreeMap::new();
        let mut direct_owners = BTreeSet::new();
        for statement in body {
            let Stmt::ClassDef(class) = statement else { continue };
            let start = class_keyword(tokens, &class.name)
                .ok_or("no class keyword before the declaration name")?;
            if class.type_params.is_none() {
                direct_owners.insert(start);
            }
            if writes.get(class.name.as_str()) == Some(&1) {
                classes.insert(class.name.as_str(), start);
            }
        }
        Ok(Self { writes, globals, wildcard_import: names.wildcard_import, classes, direct_owners })
    }

    fn opaque(&self, name: &str) -> bool {
        self.wildcard_import || self.globals.names.contains(name)
    }

    fn multiple_writes(&self, name: &str) -> bool {
        self.writes.get(name).is_some_and(|&count| count > 1)
    }
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(tag = "outcome", rename_all = "snake_case")]
enum ModuleClassLink {
    OutsideScope,
    OpaqueModuleBinding,
    MultipleWrites,
    AuthoredClass { target_class_start: u32 },
    NoPriorClass,
}

#[derive(Debug, PartialEq, Serialize)]
pub(super) struct ModuleBase {
    class_start: u32,
    base_ordinal: usize,
    span: (u32, u32),
    #[serde(flatten)]
    link: ModuleClassLink,
}

pub(super) fn module_class_links(
    source: &str,
    body: &[Stmt],
    tokens: &Tokens,
) -> Result<Vec<ModuleBase>, &'static str> {
    let bindings = ModuleBindings::collect(body, tokens)?;
    let lookups = collect_base_lookups(source, body, tokens, true)?;
    Ok(module_base_rows(&bindings, &lookups))
}

fn module_base_rows(bindings: &ModuleBindings<'_>, lookups: &[BaseLookup<'_>]) -> Vec<ModuleBase> {
    lookups
        .iter()
        .map(|base| {
            let owner = base.class_start.expect("class anchors requested");
            let link = match base.reference.name.as_deref() {
                Some(name) if bindings.direct_owners.contains(&owner) => {
                    if bindings.opaque(name) {
                        ModuleClassLink::OpaqueModuleBinding
                    } else if bindings.multiple_writes(name) {
                        ModuleClassLink::MultipleWrites
                    } else if let Some(&start) =
                        bindings.classes.get(name).filter(|&&start| start < owner)
                    {
                        ModuleClassLink::AuthoredClass { target_class_start: start }
                    } else {
                        ModuleClassLink::NoPriorClass
                    }
                }
                _ => ModuleClassLink::OutsideScope,
            };
            ModuleBase {
                class_start: owner,
                base_ordinal: base.base_ordinal,
                span: base.span,
                link,
            }
        })
        .collect()
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(tag = "outcome", rename_all = "snake_case")]
enum ModuleImportLink {
    OutsideScope,
    OpaqueModuleBinding,
    MultipleWrites,
    NoPriorImport,
    Import {
        binding: String,
        member: String,
        module: Option<String>,
        level: u32,
        import_span: (u32, u32),
    },
}

#[derive(Debug, PartialEq, Serialize)]
struct ImportBase {
    class_start: u32,
    base_ordinal: usize,
    span: (u32, u32),
    #[serde(flatten)]
    link: ModuleImportLink,
}

#[derive(Debug, PartialEq, Serialize)]
pub(super) struct ImportedClassEvidence {
    classes: BTreeMap<String, u32>,
    bases: Vec<ImportBase>,
}

pub(super) fn imported_class_links(
    source: &str,
    body: &[Stmt],
    tokens: &Tokens,
) -> Result<ImportedClassEvidence, &'static str> {
    let bindings = ModuleBindings::collect(body, tokens)?;
    let lookups = collect_base_lookups(source, body, tokens, true)?;
    Ok(imported_class_rows(body, &bindings, &lookups))
}

fn imported_class_rows(
    body: &[Stmt],
    bindings: &ModuleBindings<'_>,
    lookups: &[BaseLookup<'_>],
) -> ImportedClassEvidence {
    let mut imports = BTreeMap::new();
    for statement in body {
        let Stmt::ImportFrom(declaration) = statement else { continue };
        if declaration.level == 0
            && declaration.module.as_ref().is_some_and(|name| name.as_str() == "__future__")
        {
            continue;
        }
        for alias in &declaration.names {
            if alias.name.as_str() != "*" {
                let name = alias.asname.as_ref().unwrap_or(&alias.name).as_str();
                imports.insert(name, (declaration, alias));
            }
        }
    }
    let bases = lookups
        .iter()
        .map(|base| {
            let owner = base.class_start.expect("class anchors requested");
            let link = match base.reference.name.as_deref() {
                Some(name) if bindings.direct_owners.contains(&owner) => {
                    if bindings.opaque(name) {
                        ModuleImportLink::OpaqueModuleBinding
                    } else if bindings.multiple_writes(name) {
                        ModuleImportLink::MultipleWrites
                    } else if let Some((declaration, alias)) = imports.get(name)
                        && alias.start().to_u32() < owner
                    {
                        ModuleImportLink::Import {
                            binding: name.to_owned(),
                            member: alias.name.as_str().to_owned(),
                            module: declaration
                                .module
                                .as_ref()
                                .map(|name| name.as_str().to_owned()),
                            level: declaration.level,
                            import_span: (alias.start().to_u32(), alias.end().to_u32()),
                        }
                    } else {
                        ModuleImportLink::NoPriorImport
                    }
                }
                _ => ModuleImportLink::OutsideScope,
            };
            ImportBase {
                class_start: owner,
                base_ordinal: base.base_ordinal,
                span: base.span,
                link,
            }
        })
        .collect();
    let classes = bindings
        .classes
        .iter()
        .filter(|(name, _)| !bindings.opaque(name))
        .map(|(&name, &start)| (name.to_owned(), start))
        .collect();
    ImportedClassEvidence { classes, bases }
}

#[derive(Serialize)]
pub(super) struct RetainedImportFacts {
    classes: Vec<(String, u32)>,
    bases: Vec<ImportBase>,
}

pub(super) fn retained_import_facts(
    source: &str,
    body: &[Stmt],
    tokens: &Tokens,
) -> Result<(Vec<ModuleBase>, RetainedImportFacts), &'static str> {
    let bindings = ModuleBindings::collect(body, tokens)?;
    let lookups = collect_base_lookups(source, body, tokens, true)?;
    let bases = module_base_rows(&bindings, &lookups);
    let imported = imported_class_rows(body, &bindings, &lookups);
    Ok((
        bases,
        RetainedImportFacts {
            classes: imported.classes.into_iter().collect(),
            bases: imported.bases,
        },
    ))
}
