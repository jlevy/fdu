//! Native JavaScript and TypeScript candidate for the frozen corpus projections.
//! Parse complete original bytes and emit facts only after whole-file admission.

use std::{
    env,
    ffi::OsString,
    fmt::Write as _,
    fs,
    hint::black_box,
    io::{self, Read, Write},
    num::NonZeroUsize,
    path::{Path, PathBuf},
    process::ExitCode,
    time::Instant,
};

use fdu_native_frontend_probes::{benchmark_checksum, worker_protocol};
use oxc_allocator::Allocator;
use oxc_ast::AstKind;
use oxc_ast::ast::{
    BindingIdentifier, BindingPattern, Class, ClassElement, ClassType, Declaration,
    ExportAllDeclaration, ExportDefaultDeclarationKind, ExportFromDeclaration, Expression,
    FormalParameter, Function, FunctionType, ImportDeclaration, ImportExpression,
    ImportOrExportKind, MethodDefinitionKind, Program, PropertyKey, Statement, StringLiteral,
    TSAccessibility, TemplateElement, VariableDeclaration,
};
use oxc_ast_visit::{Visit, walk};
use oxc_parser::Parser;
use oxc_span::{GetSpan, SourceType, Span};
use serde::Serialize;
use serde_json::value::RawValue;

#[path = "javascript/admission.rs"]
mod admission;
#[path = "javascript/class_expression_members.rs"]
mod class_expression_members;
#[path = "javascript/class_expressions.rs"]
mod class_expressions;
#[path = "javascript/commonjs.rs"]
mod commonjs;
#[path = "javascript/enum_members.rs"]
mod enum_members;
#[path = "javascript/function_expressions.rs"]
mod function_expressions;
#[path = "javascript/interface_members.rs"]
mod interface_members;
#[cfg(feature = "swc-next-benchmark")]
#[path = "javascript/parser_pair.rs"]
mod parser_pair;
#[cfg(feature = "swc-next-benchmark")]
#[path = "javascript/swc_entities.rs"]
mod swc_entities;

#[path = "javascript/module_arrows.rs"]
mod module_arrows;

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum FunctionRole {
    Signature,
    Implementation,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum DeclarationFact {
    Function { name: String, start: u32, end: u32, group: u32, role: FunctionRole },
    GenericArrow { name: String, start: u32, end: u32 },
}

#[derive(Debug, PartialEq, Eq, Serialize)]
struct TemplateRaw {
    kind: &'static str,
    start: u32,
    end: u32,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum ImportKind {
    StaticImport,
    ExportFrom,
    DynamicImport,
}

#[derive(Debug, Serialize)]
#[serde(untagged)]
enum ImportSpecifier {
    Unicode(String),
    EscapedUtf16(Box<RawValue>),
}

impl ImportSpecifier {
    fn from_literal(literal: &StringLiteral<'_>) -> io::Result<Self> {
        if let Some(specifier) = literal.value.as_str() {
            return Ok(Self::Unicode(specifier.to_owned()));
        }

        // Escape every code unit so the JSON value preserves lone surrogates.
        let mut json = String::from("\"");
        for unit in literal.value.encode_utf16() {
            write!(json, "\\u{unit:04x}").map_err(io::Error::other)?;
        }
        json.push('"');
        RawValue::from_string(json).map(Self::EscapedUtf16).map_err(io::Error::other)
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct ImportFact {
    kind: ImportKind,
    start: u32,
    end: u32,
    raw: String,
    specifier: ImportSpecifier,
    statement_type_only: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Projection {
    declarations: Vec<DeclarationFact>,
    template_raw: Vec<TemplateRaw>,
    imports: Vec<ImportFact>,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum EntityKind {
    Function,
    Class,
    Interface,
    TypeAlias,
    Enum,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
struct EntityFact {
    kind: EntityKind,
    name: String,
    start: u32,
    end: u32,
    owner: Option<u32>,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
struct EntityProjection {
    entities: Vec<EntityFact>,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum MemberKind {
    Constructor,
    Method,
    Getter,
    Setter,
    Field,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
struct MemberFact<'source> {
    kind: MemberKind,
    name: &'source str,
    start: u32,
    end: u32,
    owner: u32,
    r#static: bool,
}

#[derive(Debug, Serialize)]
struct MemberProjection<'source> {
    members: Vec<MemberFact<'source>>,
    #[serde(rename = "computedMembers", skip_serializing_if = "Option::is_none")]
    computed_members: Option<Vec<MemberFact<'source>>>,
}

enum TopLevel<'ast, 'source> {
    Function(&'ast Function<'source>),
    Variables(&'ast VariableDeclaration<'source>),
}

impl<'ast, 'source> TopLevel<'ast, 'source> {
    fn from_statement(statement: &'ast Statement<'source>) -> Option<Self> {
        match statement {
            Statement::FunctionDeclaration(function) => Some(Self::Function(function)),
            Statement::VariableDeclaration(variables) => Some(Self::Variables(variables)),
            Statement::ExportDeclaration(export) => match &export.declaration {
                Declaration::FunctionDeclaration(function) => Some(Self::Function(function)),
                Declaration::VariableDeclaration(variables) => Some(Self::Variables(variables)),
                _ => None,
            },
            Statement::ExportDefaultDeclaration(export) => match &export.declaration {
                ExportDefaultDeclarationKind::FunctionDeclaration(function) => {
                    Some(Self::Function(function))
                }
                _ => None,
            },
            _ => None,
        }
    }
}

fn function_fact<'a>(
    function: &'a Function<'_>,
    overload: &mut Option<(&'a str, u32)>,
) -> Option<DeclarationFact> {
    let BindingIdentifier { name, span, .. } = function.id.as_ref()?;
    let name = name.as_str();
    let Span { start, end, .. } = *span;
    let group =
        overload.filter(|(previous, _)| *previous == name).map_or(start, |(_, group)| group);
    let role = if function.r#type == FunctionType::TSDeclareFunction {
        *overload = Some((name, group));
        FunctionRole::Signature
    } else {
        *overload = None;
        FunctionRole::Implementation
    };
    Some(DeclarationFact::Function { name: name.to_owned(), start, end, group, role })
}

fn generic_arrow_facts(
    variables: &VariableDeclaration<'_>,
) -> impl Iterator<Item = DeclarationFact> {
    variables.declarations.iter().filter_map(|declarator| {
        let BindingPattern::BindingIdentifier(identifier) = &declarator.id else {
            return None;
        };
        let Some(Expression::ArrowFunctionExpression(arrow)) = &declarator.init else {
            return None;
        };
        arrow.type_parameters.as_ref()?;
        Some(DeclarationFact::GenericArrow {
            name: identifier.name.as_str().to_owned(),
            start: identifier.span.start,
            end: identifier.span.end,
        })
    })
}

fn declaration_facts(program: &Program<'_>) -> Vec<DeclarationFact> {
    let mut facts = Vec::new();
    let mut overload = None;
    for statement in &program.body {
        match TopLevel::from_statement(statement) {
            Some(TopLevel::Function(function)) => {
                if let Some(fact) = function_fact(function, &mut overload) {
                    facts.push(fact);
                } else {
                    overload = None;
                }
            }
            Some(TopLevel::Variables(variables)) => {
                overload = None;
                facts.extend(generic_arrow_facts(variables));
            }
            None => overload = None,
        }
    }
    facts
}

struct ImportReference {
    kind: ImportKind,
    span: Span,
    specifier: io::Result<ImportSpecifier>,
    statement_type_only: bool,
}

impl ImportReference {
    fn into_fact(self, source: &str) -> io::Result<ImportFact> {
        let Span { start, end, .. } = self.span;
        let raw = source.get(start as usize..end as usize).ok_or_else(|| {
            io::Error::new(io::ErrorKind::InvalidData, "import span is outside the original UTF-8")
        })?;
        Ok(ImportFact {
            kind: self.kind,
            start,
            end,
            raw: raw.to_owned(),
            specifier: self.specifier?,
            statement_type_only: self.statement_type_only,
        })
    }
}

#[derive(Default)]
struct Occurrences {
    templates: Vec<TemplateRaw>,
    imports: Vec<ImportReference>,
}

impl Occurrences {
    fn add_import(
        &mut self,
        kind: ImportKind,
        literal: &StringLiteral<'_>,
        statement_type_only: bool,
    ) {
        self.imports.push(ImportReference {
            kind,
            span: literal.span,
            specifier: ImportSpecifier::from_literal(literal),
            statement_type_only,
        });
    }
}

impl<'source> Visit<'source> for Occurrences {
    fn visit_template_element(&mut self, element: &TemplateElement<'source>) {
        // The native span already excludes delimiters and contains byte offsets.
        let Span { start, end, .. } = element.span;
        self.templates.push(TemplateRaw { kind: "template_raw", start, end });
    }

    fn visit_import_declaration(&mut self, declaration: &ImportDeclaration<'source>) {
        self.add_import(
            ImportKind::StaticImport,
            &declaration.source,
            declaration.import_kind == ImportOrExportKind::Type,
        );
        walk::walk_import_declaration(self, declaration);
    }

    fn visit_export_from_declaration(&mut self, declaration: &ExportFromDeclaration<'source>) {
        self.add_import(
            ImportKind::ExportFrom,
            &declaration.source,
            declaration.export_kind == ImportOrExportKind::Type,
        );
        walk::walk_export_from_declaration(self, declaration);
    }

    fn visit_export_all_declaration(&mut self, declaration: &ExportAllDeclaration<'source>) {
        self.add_import(
            ImportKind::ExportFrom,
            &declaration.source,
            declaration.export_kind == ImportOrExportKind::Type,
        );
        walk::walk_export_all_declaration(self, declaration);
    }

    fn visit_import_expression(&mut self, expression: &ImportExpression<'source>) {
        let mut specifier = &expression.source;
        while let Expression::ParenthesizedExpression(parenthesized) = specifier {
            specifier = &parenthesized.expression;
        }
        if let Expression::StringLiteral(literal) = specifier {
            self.add_import(ImportKind::DynamicImport, literal, false);
        }
        walk::walk_import_expression(self, expression);
    }
}

fn named_entity<'source>(
    kind: AstKind<'source>,
) -> Option<(EntityKind, &'source BindingIdentifier<'source>)> {
    match kind {
        AstKind::Function(function)
            if matches!(
                function.r#type,
                FunctionType::FunctionDeclaration | FunctionType::TSDeclareFunction
            ) =>
        {
            Some((EntityKind::Function, function.id.as_ref()?))
        }
        AstKind::Class(class) if class.r#type == ClassType::ClassDeclaration => {
            Some((EntityKind::Class, class.id.as_ref()?))
        }
        AstKind::TSInterfaceDeclaration(interface) => Some((EntityKind::Interface, &interface.id)),
        AstKind::TSTypeAliasDeclaration(alias) => Some((EntityKind::TypeAlias, &alias.id)),
        AstKind::TSEnumDeclaration(enumeration) => Some((EntityKind::Enum, &enumeration.id)),
        _ => None,
    }
}

#[derive(Default)]
struct Entities {
    owners: Vec<u32>,
    facts: Vec<EntityFact>,
}

impl<'source> Visit<'source> for Entities {
    fn enter_node(&mut self, node: AstKind<'source>) {
        if let Some((kind, identifier)) = named_entity(node) {
            let Span { start, end, .. } = identifier.span;
            self.facts.push(EntityFact {
                kind,
                name: identifier.name.as_str().to_owned(),
                start,
                end,
                owner: self.owners.last().copied(),
            });
            self.owners.push(start);
        }
    }

    fn leave_node(&mut self, node: AstKind<'source>) {
        if let Some((_, identifier)) = named_entity(node) {
            let owner = self.owners.pop();
            debug_assert_eq!(owner, Some(identifier.span.start));
        }
    }
}

fn parse<'source>(
    allocator: &'source Allocator,
    source: &'source str,
    path: &Path,
) -> io::Result<Program<'source>> {
    let source_type = SourceType::from_path(path)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
    let source_type =
        if source_type.is_javascript() { source_type.with_jsx(true) } else { source_type };
    parse_as(allocator, source, source_type)
}

fn parse_as<'source>(
    allocator: &'source Allocator,
    source: &'source str,
    source_type: SourceType,
) -> io::Result<Program<'source>> {
    let parsed = Parser::new(allocator, source, source_type).parse();
    if parsed.fatal_error || !parsed.diagnostics.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("{:?}", parsed.diagnostics),
        ));
    }

    Ok(parsed.program)
}

fn project(source: &str, path: &Path) -> io::Result<Projection> {
    let allocator = Allocator::default();
    let program = parse(&allocator, source, path)?;
    let declarations = declaration_facts(&program);
    let mut occurrences = Occurrences::default();
    occurrences.visit_program(&program);
    occurrences.templates.sort_unstable_by_key(|fact| (fact.start, fact.end));
    let mut imports = occurrences
        .imports
        .into_iter()
        .map(|reference| reference.into_fact(source))
        .collect::<io::Result<Vec<_>>>()?;
    imports.sort_unstable_by_key(|fact| (fact.start, fact.end));
    Ok(Projection { declarations, template_raw: occurrences.templates, imports })
}

fn project_entities(source: &str, path: &Path) -> io::Result<EntityProjection> {
    let allocator = Allocator::default();
    let program = parse(&allocator, source, path)?;
    Ok(entity_facts(&program))
}

fn entity_facts(program: &Program<'_>) -> EntityProjection {
    let mut visitor = Entities::default();
    visitor.visit_program(program);
    visitor.facts.sort_unstable_by_key(|fact| fact.start);
    EntityProjection { entities: visitor.facts }
}

struct MemberAnchor {
    kind: MemberKind,
    span: Span,
    owner: u32,
    r#static: bool,
    computed: bool,
}

impl MemberAnchor {
    fn from_element(element: &ClassElement<'_>, owner: u32) -> Option<Self> {
        let (kind, key, r#static, computed) = match element {
            ClassElement::MethodDefinition(method) => {
                let kind = match method.kind {
                    MethodDefinitionKind::Constructor => MemberKind::Constructor,
                    MethodDefinitionKind::Method => MemberKind::Method,
                    MethodDefinitionKind::Get => MemberKind::Getter,
                    MethodDefinitionKind::Set => MemberKind::Setter,
                };
                (kind, &method.key, method.r#static, method.computed)
            }
            ClassElement::PropertyDefinition(field) => {
                (MemberKind::Field, &field.key, field.r#static, field.computed)
            }
            ClassElement::AccessorProperty(accessor) => {
                (MemberKind::Field, &accessor.key, accessor.r#static, accessor.computed)
            }
            _ => return None,
        };
        if !computed
            && !matches!(
                key,
                PropertyKey::StaticIdentifier(_)
                    | PropertyKey::PrivateIdentifier(_)
                    | PropertyKey::StringLiteral(_)
                    | PropertyKey::NumericLiteral(_)
                    | PropertyKey::BigIntLiteral(_)
            )
        {
            return None;
        }
        Some(Self { kind, span: key.span(), owner, r#static, computed })
    }

    fn into_fact(self, source: &str) -> io::Result<MemberFact<'_>> {
        let Span { start, end, .. } = self.span;
        let name = source.get(start as usize..end as usize).ok_or_else(|| {
            io::Error::new(io::ErrorKind::InvalidData, "member span is outside the original UTF-8")
        })?;
        Ok(MemberFact {
            kind: self.kind,
            name,
            start,
            end,
            owner: self.owner,
            r#static: self.r#static,
        })
    }
}

#[derive(Default)]
struct Members {
    anchors: Vec<MemberAnchor>,
}

impl<'source> Visit<'source> for Members {
    fn visit_class(&mut self, class: &Class<'source>) {
        if class.r#type == ClassType::ClassDeclaration
            && let Some(identifier) = &class.id
        {
            self.anchors.extend(
                class.body.body.iter().filter_map(|element| {
                    MemberAnchor::from_element(element, identifier.span.start)
                }),
            );
        }
        walk::walk_class(self, class);
    }
}

fn project_members<'source>(
    source: &'source str,
    path: &Path,
    include_computed: bool,
) -> io::Result<MemberProjection<'source>> {
    let allocator = Allocator::default();
    let program = parse(&allocator, source, path)?;
    let mut visitor = Members::default();
    visitor.visit_program(&program);
    visitor.anchors.sort_unstable_by_key(|anchor| anchor.span.start);
    let mut members = Vec::new();
    let mut computed_members = include_computed.then(Vec::new);
    for anchor in visitor.anchors {
        if anchor.computed {
            if let Some(computed_members) = &mut computed_members {
                computed_members.push(anchor.into_fact(source)?);
            }
        } else {
            members.push(anchor.into_fact(source)?);
        }
    }
    Ok(MemberProjection { members, computed_members })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ParameterProperty<'source> {
    kind: &'static str,
    name: &'source str,
    start: u32,
    end: u32,
    owner: u32,
    accessibility: Option<&'static str>,
    readonly: bool,
    r#override: bool,
    optional: bool,
    type_span: Option<[u32; 2]>,
    default_span: Option<[u32; 2]>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ParameterPropertyProjection<'source> {
    parameter_properties: Vec<ParameterProperty<'source>>,
}

struct ParameterProperties<'source> {
    source: &'source str,
    facts: Vec<ParameterProperty<'source>>,
    error: Option<io::Error>,
}

impl ParameterProperties<'_> {
    fn collect(&mut self, class: &Class<'_>, owner: Option<u32>) -> io::Result<()> {
        for element in &class.body.body {
            let ClassElement::MethodDefinition(constructor) = element else { continue };
            if constructor.kind == MethodDefinitionKind::Method
                && constructor.r#static
                && !constructor.computed
                && constructor.key.is_specific_static_name("constructor")
            {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "A constructor declaration cannot have a static modifier",
                ));
            }
            if constructor.kind != MethodDefinitionKind::Constructor {
                continue;
            }
            // The parser exposes these written forms without diagnosing them in TypeScript.
            if constructor.r#override || !constructor.decorators.is_empty() {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "A constructor declaration cannot have override or decorators",
                ));
            }
            for parameter in &constructor.value.params.items {
                if !is_parameter_property(parameter) {
                    continue;
                }
                if constructor.value.body.is_none() {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        "Parameter property requires a constructor implementation",
                    ));
                }
                let Some(owner) = owner else { continue };
                let ident = parameter.pattern.get_binding_identifier().ok_or_else(|| {
                    io::Error::new(
                        io::ErrorKind::InvalidData,
                        "Parameter property requires a binding identifier",
                    )
                })?;
                let Span { start, end, .. } = ident.span;
                let name = self.source.get(start as usize..end as usize).ok_or_else(|| {
                    io::Error::new(
                        io::ErrorKind::InvalidData,
                        "Parameter property name span is outside the original UTF-8",
                    )
                })?;
                let accessibility =
                    parameter.accessibility.map(|accessibility| match accessibility {
                        TSAccessibility::Public => "public",
                        TSAccessibility::Protected => "protected",
                        TSAccessibility::Private => "private",
                    });
                let range = |span: Span| [span.start, span.end];
                self.facts.push(ParameterProperty {
                    kind: "parameter_property",
                    name,
                    start,
                    end,
                    owner,
                    accessibility,
                    readonly: parameter.readonly,
                    r#override: parameter.r#override,
                    optional: parameter.optional,
                    type_span: parameter
                        .type_annotation
                        .as_ref()
                        .map(|annotation| range(annotation.type_annotation.span())),
                    default_span: parameter
                        .initializer
                        .as_ref()
                        .map(|initializer| range(initializer.span())),
                });
            }
        }
        Ok(())
    }
}

fn is_parameter_property(parameter: &FormalParameter<'_>) -> bool {
    parameter.accessibility.is_some() || parameter.readonly || parameter.r#override
}

impl<'ast> Visit<'ast> for ParameterProperties<'_> {
    fn visit_class(&mut self, class: &Class<'ast>) {
        if self.error.is_some() {
            return;
        }
        let owner = match &class.id {
            Some(identifier) if class.r#type == ClassType::ClassDeclaration => {
                Some(identifier.span.start)
            }
            _ => None,
        };
        self.error = self.collect(class, owner).err();
        walk::walk_class(self, class);
    }
}

fn project_parameter_properties<'source>(
    source: &'source str,
    path: &Path,
) -> io::Result<ParameterPropertyProjection<'source>> {
    let allocator = Allocator::default();
    let program = parse(&allocator, source, path)?;
    if !program.source_type.is_typescript() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Parameter property projection requires TypeScript",
        ));
    }
    let mut visitor = ParameterProperties { source, facts: Vec::new(), error: None };
    visitor.visit_program(&program);
    if let Some(error) = visitor.error {
        return Err(error);
    }
    visitor.facts.sort_unstable_by_key(|fact| fact.start);
    Ok(ParameterPropertyProjection { parameter_properties: visitor.facts })
}

struct BenchmarkInput {
    path: PathBuf,
    source: String,
}

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
enum BenchmarkArm {
    ParseOnly,
    ParseAndEntities,
}

#[derive(Default, Serialize)]
#[serde(rename_all = "camelCase")]
struct BenchmarkSample {
    elapsed_ns: u128,
    max_arena_capacity_bytes: usize,
    max_arena_used_bytes: usize,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct BenchmarkPair {
    first: BenchmarkArm,
    parse_only: BenchmarkSample,
    parse_and_entities: BenchmarkSample,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct BenchmarkFile<'input> {
    path: &'input Path,
    bytes: usize,
    source_checksum: String,
    entity_count: usize,
    entity_checksum: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct BenchmarkReport<'input> {
    schema: u32,
    backend: &'static str,
    projection: &'static str,
    checksum: &'static str,
    warmup_pairs: usize,
    files: Vec<BenchmarkFile<'input>>,
    pairs: Vec<BenchmarkPair>,
}

fn benchmark_arm(
    inputs: &[BenchmarkInput],
    arm: BenchmarkArm,
    mut check: impl FnMut(usize, EntityProjection) -> io::Result<()>,
) -> io::Result<BenchmarkSample> {
    let mut sample = BenchmarkSample::default();
    for (index, input) in inputs.iter().enumerate() {
        let started = Instant::now();
        let allocator = Allocator::default();
        let program = parse(&allocator, black_box(input.source.as_str()), &input.path)
            .map_err(|error| benchmark_source_error(&input.path, error))?;
        black_box(&program);
        let facts = match arm {
            BenchmarkArm::ParseOnly => None,
            BenchmarkArm::ParseAndEntities => Some(entity_facts(&program)),
        };
        black_box(&facts);
        sample.elapsed_ns += started.elapsed().as_nanos();

        // Sample the live arena after each file. These figures exclude allocations
        // outside the arena, concurrent workers, and parser temporaries already freed.
        sample.max_arena_capacity_bytes = sample.max_arena_capacity_bytes.max(allocator.capacity());
        sample.max_arena_used_bytes = sample.max_arena_used_bytes.max(allocator.used_bytes());
        if let Some(facts) = facts {
            check(index, facts)?;
        }
    }
    Ok(sample)
}

fn benchmark_pair(
    inputs: &[BenchmarkInput],
    first: BenchmarkArm,
    check: impl FnMut(usize, EntityProjection) -> io::Result<()>,
) -> io::Result<BenchmarkPair> {
    let parse_only = || benchmark_arm(inputs, BenchmarkArm::ParseOnly, |_, _| Ok(()));
    let parse_and_entities = || benchmark_arm(inputs, BenchmarkArm::ParseAndEntities, check);
    let (parse_only, parse_and_entities) = match first {
        BenchmarkArm::ParseOnly => (parse_only()?, parse_and_entities()?),
        BenchmarkArm::ParseAndEntities => {
            let projected = parse_and_entities()?;
            (parse_only()?, projected)
        }
    };
    Ok(BenchmarkPair { first, parse_only, parse_and_entities })
}

fn benchmark(inputs: &[BenchmarkInput], rounds: NonZeroUsize) -> io::Result<BenchmarkReport<'_>> {
    let mut expected = Vec::with_capacity(inputs.len());
    benchmark_pair(inputs, BenchmarkArm::ParseAndEntities, |_, facts| {
        expected.push(facts);
        Ok(())
    })?;

    let mut pairs = Vec::new();
    pairs.try_reserve_exact(rounds.get()).map_err(io::Error::other)?;
    for round in 0..rounds.get() {
        let first =
            if round % 2 == 0 { BenchmarkArm::ParseOnly } else { BenchmarkArm::ParseAndEntities };
        pairs.push(benchmark_pair(inputs, first, |index, facts| {
            if facts != expected[index] {
                return Err(io::Error::other(format!(
                    "{}: entity projection changed after warmup",
                    inputs[index].path.display()
                )));
            }
            Ok(())
        })?);
    }

    let files = inputs
        .iter()
        .zip(expected)
        .map(|(input, facts)| {
            let encoded = serde_json::to_vec(&facts).map_err(io::Error::other)?;
            Ok(BenchmarkFile {
                path: &input.path,
                bytes: input.source.len(),
                source_checksum: benchmark_checksum(input.source.as_bytes()),
                entity_count: facts.entities.len(),
                entity_checksum: benchmark_checksum(&encoded),
            })
        })
        .collect::<io::Result<Vec<_>>>()?;
    Ok(BenchmarkReport {
        schema: 1,
        backend: "oxc-0.159.0",
        projection: "js-ts-authored-entities-v1",
        checksum: "fnv1a64",
        warmup_pairs: 1,
        files,
        pairs,
    })
}

fn benchmark_source_error(path: &Path, error: io::Error) -> io::Error {
    io::Error::new(error.kind(), format!("{}: {error}", path.display()))
}

fn run_benchmark(arguments: impl Iterator<Item = OsString>) -> io::Result<()> {
    let (rounds, inputs) = benchmark_inputs(arguments, "--benchmark")?;
    let report = benchmark(&inputs, rounds)?;
    let json = serde_json::to_string(&report).map_err(io::Error::other)?;
    writeln!(io::stdout().lock(), "{json}")
}

fn benchmark_inputs(
    mut arguments: impl Iterator<Item = OsString>,
    mode: &str,
) -> io::Result<(NonZeroUsize, Vec<BenchmarkInput>)> {
    let usage = || {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("usage: javascript-probe {mode} ROUNDS [--] FILE..."),
        )
    };
    let rounds = arguments
        .next()
        .and_then(|argument| argument.to_str().and_then(|value| value.parse().ok()))
        .ok_or_else(usage)?;
    let mut paths = arguments.peekable();
    if paths.peek().is_some_and(|argument| argument == "--") {
        paths.next();
    }
    let inputs = paths
        .map(|path| {
            let path = PathBuf::from(path);
            let source =
                fs::read_to_string(&path).map_err(|error| benchmark_source_error(&path, error))?;
            Ok(BenchmarkInput { path, source })
        })
        .collect::<io::Result<Vec<_>>>()?;
    if inputs.is_empty() {
        return Err(usage());
    }
    Ok((rounds, inputs))
}

enum ProbeProjection {
    Original,
    Entities,
    #[cfg(feature = "swc-next-benchmark")]
    SwcEntities,
    #[cfg(feature = "swc-next-benchmark")]
    SwcCompilerProfileEntities,
    Members {
        include_computed: bool,
    },
    ParameterProperties,
    InterfaceMembers,
    EnumMembers,
    CommonJsRequires,
    ModuleArrows,
    ClassExpressions,
    ClassExpressionMembers,
    ClassExpressionAsync,
    #[cfg(feature = "swc-next-benchmark")]
    TypeScriptClassExpressionMembers,
    FunctionExpressions,
}

fn serve_worker(input: impl Read, output: impl Write) -> io::Result<()> {
    worker_protocol::serve(input, output, |request, response| {
        let path = Path::new(&request.source_name);
        match project_entities(&request.source, path) {
            Ok(projection) => response.complete(&projection),
            Err(error) if error.kind() == io::ErrorKind::InvalidData => {
                response.refuse(&error.to_string())
            }
            Err(error) => Err(error),
        }
    })
}

fn run() -> io::Result<()> {
    let mut arguments = env::args_os().skip(1);
    let first = arguments.next();
    if first.as_ref().is_some_and(|argument| argument == "--worker") {
        if arguments.next().is_some() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "usage: javascript-probe --worker",
            ));
        }
        return serve_worker(io::stdin().lock(), io::stdout().lock()).map_err(io::Error::other);
    }
    if first.as_ref().is_some_and(|argument| argument == "--benchmark") {
        return run_benchmark(arguments);
    }
    #[cfg(feature = "swc-next-benchmark")]
    if first.as_ref().is_some_and(|argument| argument == "--benchmark-parser-pair") {
        return parser_pair::run(arguments);
    }
    #[cfg(feature = "swc-next-benchmark")]
    if first.as_ref().is_some_and(|argument| argument == "--benchmark-entity-pair") {
        return parser_pair::projected::run(arguments);
    }
    #[cfg(feature = "swc-next-benchmark")]
    if first.as_ref().is_some_and(|argument| argument == "--benchmark-entity-arm") {
        return parser_pair::projected::run_arm(arguments);
    }
    let (projection, first) = match first.as_deref().and_then(|argument| argument.to_str()) {
        Some("--entities") => (ProbeProjection::Entities, arguments.next()),
        #[cfg(feature = "swc-next-benchmark")]
        Some("--swc-entities") => (ProbeProjection::SwcEntities, arguments.next()),
        #[cfg(feature = "swc-next-benchmark")]
        Some("--swc-compiler-profile-entities") => {
            (ProbeProjection::SwcCompilerProfileEntities, arguments.next())
        }
        Some("--members") => {
            (ProbeProjection::Members { include_computed: false }, arguments.next())
        }
        Some("--member-keys") => {
            (ProbeProjection::Members { include_computed: true }, arguments.next())
        }
        Some("--parameter-properties") => (ProbeProjection::ParameterProperties, arguments.next()),
        Some("--interface-members") => (ProbeProjection::InterfaceMembers, arguments.next()),
        Some("--enum-members") => (ProbeProjection::EnumMembers, arguments.next()),
        Some("--commonjs-requires") => (ProbeProjection::CommonJsRequires, arguments.next()),
        Some("--module-arrows") => (ProbeProjection::ModuleArrows, arguments.next()),
        Some("--class-expressions") => (ProbeProjection::ClassExpressions, arguments.next()),
        Some("--class-expression-members") => {
            (ProbeProjection::ClassExpressionMembers, arguments.next())
        }
        #[cfg(feature = "swc-next-benchmark")]
        Some("--typescript-class-expression-members") => {
            (ProbeProjection::TypeScriptClassExpressionMembers, arguments.next())
        }
        Some("--class-expression-async") => {
            (ProbeProjection::ClassExpressionAsync, arguments.next())
        }
        Some("--function-expressions") => (ProbeProjection::FunctionExpressions, arguments.next()),
        _ => (ProbeProjection::Original, first),
    };
    let (source_name, source) = match (first, arguments.next(), arguments.next()) {
        (Some(mode), Some(source_name), None) if mode == "--stdin" => {
            let mut source = String::new();
            io::stdin().lock().read_to_string(&mut source)?;
            (source_name, source)
        }
        (Some(path), None, None)
            if matches!(projection, ProbeProjection::Original) && path != "--stdin" =>
        {
            let source = fs::read_to_string(&path)?;
            (path, source)
        }
        _ => {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "usage: javascript-probe SOURCE_PATH | javascript-probe [--entities | --swc-entities (optional build) | --swc-compiler-profile-entities (optional build) | --members | --member-keys | --parameter-properties | --interface-members | --enum-members | --commonjs-requires | --module-arrows | --class-expressions | --class-expression-members | --class-expression-async | --typescript-class-expression-members (optional build; TypeScript/TSX) | --function-expressions] --stdin SOURCE_NAME | javascript-probe --benchmark ROUNDS [--] FILE... | javascript-probe --benchmark-entity-pair ROUNDS [--] FILE... (optional build) | javascript-probe --benchmark-entity-arm oxc|swc-next ROUNDS [--] FILE... (optional build) | javascript-probe --worker",
            ));
        }
    };
    let mut output = io::stdout().lock();
    let path = Path::new(&source_name);
    match projection {
        ProbeProjection::Entities => {
            serde_json::to_writer(&mut output, &project_entities(&source, path)?)
        }
        #[cfg(feature = "swc-next-benchmark")]
        ProbeProjection::SwcEntities => {
            serde_json::to_writer(&mut output, &swc_entities::project(&source, path)?)
        }
        #[cfg(feature = "swc-next-benchmark")]
        ProbeProjection::SwcCompilerProfileEntities => serde_json::to_writer(
            &mut output,
            &swc_entities::project_compiler_profile(&source, path)?,
        ),
        ProbeProjection::Members { include_computed } => {
            serde_json::to_writer(&mut output, &project_members(&source, path, include_computed)?)
        }
        ProbeProjection::ParameterProperties => {
            serde_json::to_writer(&mut output, &project_parameter_properties(&source, path)?)
        }
        ProbeProjection::InterfaceMembers => {
            serde_json::to_writer(&mut output, &interface_members::project(&source, path)?)
        }
        ProbeProjection::EnumMembers => {
            serde_json::to_writer(&mut output, &enum_members::project(&source, path)?)
        }
        ProbeProjection::CommonJsRequires => {
            serde_json::to_writer(&mut output, &commonjs::project(&source, path)?)
        }
        ProbeProjection::ModuleArrows => {
            serde_json::to_writer(&mut output, &module_arrows::project(&source, path)?)
        }
        ProbeProjection::ClassExpressions => {
            serde_json::to_writer(&mut output, &class_expressions::project(&source, path)?)
        }
        ProbeProjection::ClassExpressionMembers => {
            serde_json::to_writer(&mut output, &class_expression_members::project(&source, path)?)
        }
        #[cfg(feature = "swc-next-benchmark")]
        ProbeProjection::TypeScriptClassExpressionMembers => serde_json::to_writer(
            &mut output,
            &swc_entities::typescript_class_expression_members::project(&source, path)?,
        ),
        ProbeProjection::ClassExpressionAsync => serde_json::to_writer(
            &mut output,
            &class_expression_members::project_async(&source, path)?,
        ),
        ProbeProjection::FunctionExpressions => {
            serde_json::to_writer(&mut output, &function_expressions::project(&source, path)?)
        }
        ProbeProjection::Original => serde_json::to_writer(&mut output, &project(&source, path)?),
    }
    .map_err(io::Error::other)?;
    writeln!(output)
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("javascript-probe: {error}");
            if error.kind() == io::ErrorKind::InvalidData {
                ExitCode::from(2)
            } else {
                ExitCode::FAILURE
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn slice(source: &str, start: u32, end: u32) -> &str {
        &source[start as usize..end as usize]
    }

    #[test]
    fn worker_uses_framed_bytes_and_dialect_and_recovers_after_refusal() {
        let mut input = Vec::new();
        let cases = [
            (1, "absent/source.ts", "// 🦀\r\ninterface Named {}"),
            (2, "absent/source.js", "interface Refused {}"),
            (3, "absent/view.jsx", "function view() { return <span/>; }"),
        ];
        for (id, source_name, source) in cases {
            let request = serde_json::to_vec(&serde_json::json!({
                "id": id, "sourceName": source_name, "source": source,
            }))
            .unwrap();
            input.extend(u32::try_from(request.len()).unwrap().to_be_bytes());
            input.extend(request);
        }
        let mut output = Vec::new();
        serve_worker(input.as_slice(), &mut output).unwrap();
        let mut remaining = output.as_slice();
        for (id, source_name, source) in cases {
            let mut prefix = [0u8; 4];
            remaining.read_exact(&mut prefix).unwrap();
            let (payload, tail) = remaining.split_at(u32::from_be_bytes(prefix) as usize);
            remaining = tail;
            let reply: serde_json::Value = serde_json::from_slice(payload).unwrap();
            assert_eq!(reply["id"], id);
            if id == 2 {
                assert_eq!(reply["status"], "error");
                assert_eq!(reply["error"]["code"], "source_refused");
            } else {
                let expected = project_entities(source, Path::new(source_name)).unwrap();
                assert_eq!(reply["status"], "complete");
                assert_eq!(reply["payload"], serde_json::to_value(expected).unwrap());
            }
        }
        assert!(remaining.is_empty());
    }

    #[test]
    fn benchmark_receipt_identifies_the_original_bytes_and_paired_projection() {
        let inputs = [
            BenchmarkInput {
                path: "program.ts".into(),
                source: "// café 🦀\r\nclass Outer { method() { function inner() {} } }".into(),
            },
            BenchmarkInput { path: "empty.js".into(), source: "// no named declarations".into() },
        ];
        let receipt = benchmark(&inputs, NonZeroUsize::new(3).unwrap()).unwrap();
        let json = serde_json::to_value(&receipt).unwrap();
        assert_eq!(json["warmupPairs"], 1);
        assert_eq!(json["pairs"][0]["first"], "parseOnly");
        assert_eq!(json["pairs"][1]["first"], "parseAndEntities");
        assert_eq!(json["pairs"][2]["first"], "parseOnly");
        assert_eq!(json["files"][0]["entityCount"], 2);
        assert_eq!(json["files"][1]["entityCount"], 0);
        assert_eq!(benchmark_checksum(b"hello"), "a430d84680aabd0b");
        for (file, input) in receipt.files.iter().zip(&inputs) {
            let normal = project_entities(&input.source, &input.path).unwrap();
            assert_eq!(
                file.entity_checksum,
                benchmark_checksum(&serde_json::to_vec(&normal).unwrap())
            );
            assert_eq!(file.source_checksum, benchmark_checksum(input.source.as_bytes()));
            assert_eq!(file.bytes, input.source.len());
        }
        for pair in receipt.pairs {
            for arm in [pair.parse_only, pair.parse_and_entities] {
                assert!(arm.max_arena_capacity_bytes >= arm.max_arena_used_bytes);
                assert!(arm.max_arena_used_bytes > 0);
            }
        }
    }

    #[test]
    fn benchmark_rejects_the_cohort_if_any_file_fails_the_syntactic_gate() {
        let inputs = [
            BenchmarkInput { path: "valid.ts".into(), source: "function before() {}".into() },
            BenchmarkInput { path: "invalid.ts".into(), source: "function after(".into() },
        ];
        let result = benchmark(&inputs, NonZeroUsize::MIN);
        assert!(matches!(result, Err(error) if error.kind() == io::ErrorKind::InvalidData
            && error.to_string().starts_with("invalid.ts: ")));
    }

    #[test]
    fn projects_named_top_level_functions_and_direct_generic_arrows() {
        let source = concat!(
            "export function lookup(x: string): string;\n",
            "export function lookup(x: number): number;\n",
            "export function lookup(x: unknown) { function local() {} return x; }\n",
            "export const identity = <T,>(x: T): T => x, ordinary = () => {};\n",
            "const wrapped = (<T,>(x: T): T => x);\n",
            "export default async function entry() {}\n",
        );
        let facts = project(source, Path::new("fixture.ts")).unwrap();
        let lookup_group = u32::try_from(source.find("lookup").unwrap()).unwrap();
        let entry_group = u32::try_from(source.find("entry").unwrap()).unwrap();
        let mut result = Vec::new();
        for fact in facts.declarations {
            match fact {
                DeclarationFact::Function { name, start, end, group, role } => {
                    assert_eq!(slice(source, start, end), name);
                    assert_eq!(group, if name == "lookup" { lookup_group } else { entry_group });
                    result.push((name, Some(role)));
                }
                DeclarationFact::GenericArrow { name, start, end } => {
                    assert_eq!(slice(source, start, end), name);
                    result.push((name, None));
                }
            }
        }
        assert_eq!(
            result,
            [
                ("lookup".into(), Some(FunctionRole::Signature)),
                ("lookup".into(), Some(FunctionRole::Signature)),
                ("lookup".into(), Some(FunctionRole::Implementation)),
                ("identity".into(), None),
                ("entry".into(), Some(FunctionRole::Implementation)),
            ]
        );
    }

    #[test]
    fn emits_original_byte_ranges_for_nested_template_quasis() {
        let source =
            concat!("// café 🐌\r\nconst v = tag\x60début\r\n$", "{\x60内部\x60}fin$", "{1}\x60;");
        let facts = project(source, Path::new("fixture.js")).unwrap();
        let quasis: Vec<_> =
            facts.template_raw.iter().map(|fact| slice(source, fact.start, fact.end)).collect();
        assert_eq!(quasis, ["début\r\n", "内部", "fin", ""]);
    }

    #[test]
    fn javascript_allows_jsx_and_typescript_selects_it_by_extension() {
        let source = "function render() {return <span>markup</span>;}";
        for path in ["fixture.js", "fixture.jsx", "fixture.mjs", "fixture.cjs", "fixture.tsx"] {
            assert_eq!(project(source, Path::new(path)).unwrap().declarations.len(), 1);
        }
        assert!(project(source, Path::new("fixture.ts")).is_err());
    }

    #[test]
    fn extracts_only_written_import_occurrences_with_original_spelling() {
        let source = concat!(
            "// café 🐌\r\n",
            "import type {Foo} from './input.js';\n",
            "import {type Bar, baz} from './mixed.js';\n",
            "export type {Foo} from \"./types.js\";\n",
            "export * from './forward.js';\n",
            "const direct = import(('./mod\\u002ejs'));\n",
            "const nested = import(import('./nested.js'));\n",
            "const unknown = import(name);\n",
            "const template = import(\x60./template.js\x60);\n",
            "const commonjs = require('./common.cjs');\n",
            "type Remote = import('./type.ts').Foo;\n",
            "import old = require('./legacy');\n",
            "export { direct };\n",
        );
        let facts = project(source, Path::new("fixture.ts")).unwrap();
        let imports: Vec<_> = facts
            .imports
            .iter()
            .map(|fact| {
                assert_eq!(slice(source, fact.start, fact.end), fact.raw);
                let ImportSpecifier::Unicode(specifier) = &fact.specifier else {
                    panic!("expected an ordinary Unicode specifier");
                };
                (&fact.kind, fact.raw.as_str(), specifier.as_str(), fact.statement_type_only)
            })
            .collect();
        assert_eq!(
            imports,
            [
                (&ImportKind::StaticImport, "'./input.js'", "./input.js", true),
                (&ImportKind::StaticImport, "'./mixed.js'", "./mixed.js", false),
                (&ImportKind::ExportFrom, "\"./types.js\"", "./types.js", true),
                (&ImportKind::ExportFrom, "'./forward.js'", "./forward.js", false),
                (&ImportKind::DynamicImport, "'./mod\\u002ejs'", "./mod.js", false),
                (&ImportKind::DynamicImport, "'./nested.js'", "./nested.js", false),
            ]
        );
    }

    #[test]
    fn reifies_original_utf16_import_code_units_without_altering_other_facts() {
        let source = include_str!("../../fixtures/javascript-import-surrogates.cjs");
        let projection = project(source, Path::new("fixture.cjs")).unwrap();
        assert_eq!(projection.declarations.len(), 1);
        assert_eq!(projection.imports.len(), 2);
        let first = &projection.imports[0];
        assert_eq!(slice(source, first.start, first.end), first.raw);
        assert_eq!(first.raw, r#""./left\uD800😀\uDC00-tail.js""#);
        let ImportSpecifier::EscapedUtf16(value) = &first.specifier else {
            panic!("expected the original UTF-16 specifier");
        };
        assert_eq!(
            value.get(),
            concat!(
                r#""\u002e\u002f\u006c\u0065\u0066\u0074\ud800\ud83d\ude00\udc00"#,
                r#"\u002d\u0074\u0061\u0069\u006c\u002e\u006a\u0073""#,
            )
        );
        let ordinary = &projection.imports[1];
        assert_eq!(slice(source, ordinary.start, ordinary.end), ordinary.raw);
        let ImportSpecifier::Unicode(specifier) = &ordinary.specifier else {
            panic!("ordinary string must use Unicode serialization");
        };
        assert_eq!(specifier, r"./literal\ud800.js");
    }

    #[test]
    fn diagnostics_refuse_the_entire_projection() {
        assert!(project("function valid() {} const = ;", Path::new("fixture.js")).is_err());
    }
}
