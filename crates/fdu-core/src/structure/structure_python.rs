//! Python code-structure extractor (`ruff_python_parser`).

use ruff_python_ast::statement_visitor::{StatementVisitor, walk_stmt};
use ruff_python_ast::{Expr, Identifier, Mod, PySourceType, PythonVersion, Stmt};
use ruff_python_parser::{ParseOptions, parse_unchecked};
use ruff_text_size::{Ranged, TextRange};

use super::{
    ByteSpan, EntityKind, ExtractionLimits, FileOutcome, FileStructure, LineIndex,
    MAX_FILE_RELATION_TARGET_BYTES, RelationKind, StructureEntity, StructureExtractor,
    StructureLanguage, StructureRelation, check_recursion_preflight, decode_utf8,
    enforce_per_file_limits,
};

/// Pure-Rust Python declaration and import extractor backed by `ruff_python_parser`.
pub(super) struct PythonExtractor;

impl StructureExtractor for PythonExtractor {
    fn id(&self) -> &'static str {
        "ruff-python"
    }

    fn version(&self) -> u16 {
        1
    }

    fn languages(&self) -> &'static [StructureLanguage] {
        &[StructureLanguage::Python]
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
        if language != StructureLanguage::Python {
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
        if let Err(capped) = check_recursion_preflight(source, language) {
            return capped;
        }

        let options =
            ParseOptions::from(PySourceType::Python).with_target_version(PythonVersion::latest());
        let parsed = parse_unchecked(text, options);
        if let Some(err) = parsed.errors().first() {
            return FileOutcome::ParseError(err.to_string());
        }
        let Mod::Module(module) = parsed.syntax() else {
            return FileOutcome::ParseError("expected a Python module".to_owned());
        };

        let mut visitor = PythonVisitor {
            text,
            line_idx: LineIndex::new(source),
            limits: *limits,
            parent: None,
            parent_is_class: false,
            entities: Vec::new(),
            relations: Vec::new(),
            relation_target_bytes: 0,
            capped: None,
        };
        visitor.visit_body(&module.body);

        if let Some(reason) = visitor.capped {
            return FileOutcome::Capped(reason);
        }
        if let Err(outcome) = enforce_per_file_limits(&visitor.entities, &visitor.relations, limits)
        {
            return outcome;
        }
        FileOutcome::Admitted(FileStructure::new(language, visitor.entities, visitor.relations))
    }
}

struct PythonVisitor<'source> {
    text: &'source str,
    line_idx: LineIndex,
    limits: ExtractionLimits,
    parent: Option<usize>,
    parent_is_class: bool,
    entities: Vec<StructureEntity>,
    relations: Vec<StructureRelation>,
    relation_target_bytes: usize,
    capped: Option<String>,
}

impl PythonVisitor<'_> {
    fn push_entity(&mut self, entity: StructureEntity) -> Option<usize> {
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
        self.entities.push(entity);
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
}

fn range_to_byte_span(range: TextRange) -> ByteSpan {
    ByteSpan::new(range.start().to_usize(), range.end().to_usize())
}

fn is_all_caps_constant(name: &str) -> bool {
    name.len() >= 2
        && name.bytes().all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
        && name.bytes().any(|b| b.is_ascii_uppercase())
}

fn is_type_alias_annotation(expr: &Expr) -> bool {
    match expr {
        Expr::Name(name) => name.id.as_str() == "TypeAlias",
        Expr::Attribute(attr) => attr.attr.as_str() == "TypeAlias",
        _ => false,
    }
}

fn simple_function_decorator_modifier(expr: &Expr) -> Option<&'static str> {
    match expr {
        Expr::Name(name) => match name.id.as_str() {
            "staticmethod" => Some("staticmethod"),
            "classmethod" => Some("classmethod"),
            "property" => Some("property"),
            _ => None,
        },
        _ => None,
    }
}

impl<'ast> StatementVisitor<'ast> for PythonVisitor<'_> {
    fn visit_stmt(&mut self, stmt: &'ast Stmt) {
        if self.capped.is_some() {
            return;
        }
        match stmt {
            Stmt::ClassDef(class_def) => {
                let byte_span = range_to_byte_span(class_def.range);
                let name_span = range_to_byte_span(class_def.name.range);
                let modifiers = if class_def.decorator_list.is_empty() {
                    Vec::new()
                } else {
                    vec!["decorated".to_owned()]
                };
                let Some(class_idx) = self.push_entity(StructureEntity::new(
                    EntityKind::Class,
                    class_def.name.as_str(),
                    self.parent,
                    byte_span,
                    name_span,
                    self.line_idx.line_span(byte_span),
                    modifiers,
                )) else {
                    return;
                };

                if let Some(arguments) = &class_def.arguments {
                    for base in &arguments.args {
                        let base_span = range_to_byte_span(base.range());
                        if let Some(raw) = self.text.get(base_span.start..base_span.end) {
                            let target = raw.trim();
                            if !target.is_empty() {
                                if !self.reserve_relation(target.len()) {
                                    return;
                                }
                                self.relations.push(StructureRelation::new(
                                    RelationKind::Inherits,
                                    Some(class_idx),
                                    target,
                                    base_span,
                                ));
                            }
                        }
                    }
                }

                let prev_parent = self.parent.replace(class_idx);
                let prev_is_class = std::mem::replace(&mut self.parent_is_class, true);
                self.visit_body(&class_def.body);
                self.parent = prev_parent;
                self.parent_is_class = prev_is_class;
            }
            Stmt::FunctionDef(func_def) => {
                let kind = if self.parent_is_class {
                    if func_def.name.as_str() == "__init__" {
                        EntityKind::Constructor
                    } else {
                        EntityKind::Method
                    }
                } else {
                    EntityKind::Function
                };
                let mut modifiers = Vec::new();
                if func_def.is_async {
                    modifiers.push("async".to_owned());
                }
                for decorator in &func_def.decorator_list {
                    if let Some(mod_name) =
                        simple_function_decorator_modifier(&decorator.expression)
                        && !modifiers.iter().any(|existing| existing == mod_name)
                    {
                        modifiers.push(mod_name.to_owned());
                    }
                }

                let byte_span = range_to_byte_span(func_def.range);
                let name_span = range_to_byte_span(func_def.name.range);
                let Some(func_idx) = self.push_entity(StructureEntity::new(
                    kind,
                    func_def.name.as_str(),
                    self.parent,
                    byte_span,
                    name_span,
                    self.line_idx.line_span(byte_span),
                    modifiers,
                )) else {
                    return;
                };

                let prev_parent = self.parent.replace(func_idx);
                let prev_is_class = std::mem::replace(&mut self.parent_is_class, false);
                self.visit_body(&func_def.body);
                self.parent = prev_parent;
                self.parent_is_class = prev_is_class;
            }
            Stmt::TypeAlias(type_alias) => {
                if let Expr::Name(name) = type_alias.name.as_ref() {
                    let byte_span = range_to_byte_span(type_alias.range);
                    let name_span = range_to_byte_span(name.range);
                    let _ = self.push_entity(StructureEntity::new(
                        EntityKind::TypeAlias,
                        name.id.as_str(),
                        self.parent,
                        byte_span,
                        name_span,
                        self.line_idx.line_span(byte_span),
                        Vec::new(),
                    ));
                }
            }
            Stmt::Assign(assign) if self.parent.is_none() => {
                let byte_span = range_to_byte_span(assign.range);
                let line_span = self.line_idx.line_span(byte_span);
                for target in &assign.targets {
                    if let Expr::Name(name) = target
                        && is_all_caps_constant(name.id.as_str())
                    {
                        let name_span = range_to_byte_span(name.range);
                        if self
                            .push_entity(StructureEntity::new(
                                EntityKind::Constant,
                                name.id.as_str(),
                                None,
                                byte_span,
                                name_span,
                                line_span,
                                Vec::new(),
                            ))
                            .is_none()
                        {
                            return;
                        }
                    }
                }
            }
            Stmt::AnnAssign(ann_assign) if self.parent.is_none() => {
                if let Expr::Name(name) = ann_assign.target.as_ref() {
                    let kind = if is_type_alias_annotation(&ann_assign.annotation) {
                        Some(EntityKind::TypeAlias)
                    } else if is_all_caps_constant(name.id.as_str()) {
                        Some(EntityKind::Constant)
                    } else {
                        None
                    };
                    if let Some(kind) = kind {
                        let byte_span = range_to_byte_span(ann_assign.range);
                        let name_span = range_to_byte_span(name.range);
                        let _ = self.push_entity(StructureEntity::new(
                            kind,
                            name.id.as_str(),
                            None,
                            byte_span,
                            name_span,
                            self.line_idx.line_span(byte_span),
                            Vec::new(),
                        ));
                    }
                }
            }
            Stmt::Import(import) => {
                for alias in &import.names {
                    let target = alias.name.as_str();
                    if !self.reserve_relation(target.len()) {
                        return;
                    }
                    self.relations.push(StructureRelation::new(
                        RelationKind::Imports,
                        self.parent,
                        target,
                        range_to_byte_span(alias.range),
                    ));
                }
            }
            Stmt::ImportFrom(import_from) => {
                let level = usize::try_from(import_from.level).unwrap_or(0);
                let module = import_from.module.as_ref().map(Identifier::as_str);
                for alias in &import_from.names {
                    let imported = alias.name.as_str();
                    let target_len = match (module, imported) {
                        (Some(mod_name), "*") => level.saturating_add(mod_name.len()),
                        (Some(mod_name), sym) => level
                            .saturating_add(mod_name.len())
                            .saturating_add(1)
                            .saturating_add(sym.len()),
                        (None, sym) => level.saturating_add(sym.len()),
                    };
                    if !self.reserve_relation(target_len) {
                        return;
                    }
                    let mut target = String::with_capacity(target_len);
                    for _ in 0..level {
                        target.push('.');
                    }
                    match (module, imported) {
                        (Some(mod_name), "*") => target.push_str(mod_name),
                        (Some(mod_name), sym) => {
                            target.push_str(mod_name);
                            target.push('.');
                            target.push_str(sym);
                        }
                        (None, sym) => target.push_str(sym),
                    }
                    self.relations.push(StructureRelation::new(
                        RelationKind::Imports,
                        self.parent,
                        target,
                        range_to_byte_span(alias.range),
                    ));
                }
            }
            _ => walk_stmt(self, stmt),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        EntityKind, ExtractionLimits, FileOutcome, FileStructure, PythonExtractor, RelationKind,
        StructureExtractor, StructureLanguage,
    };
    use crate::structure::LineSpan;

    fn extract_admitted(source: &str) -> FileStructure {
        let outcome = PythonExtractor.extract(
            StructureLanguage::Python,
            source.as_bytes(),
            &ExtractionLimits::default(),
        );
        let FileOutcome::Admitted(structure) = outcome else {
            panic!("expected FileOutcome::Admitted, got {outcome:?}");
        };
        structure
    }

    #[test]
    fn extracts_classes_methods_constructor_and_decorators() {
        let src = "\
@dataclass
class Widget(Base, pkg.Mixin, Generic[T], metaclass=Meta):
    def __init__(self, value: int) -> None:
        self.value = value

    @staticmethod
    def build() -> 'Widget':
        return Widget(0)

    @classmethod
    async def load(cls) -> 'Widget':
        return cls(1)

    @property
    def label(self) -> str:
        return str(self.value)
";
        let structure = extract_admitted(src);
        assert_eq!(structure.language, StructureLanguage::Python);
        assert_eq!(structure.entities.len(), 5);

        let widget = &structure.entities[0];
        assert_eq!(widget.kind, EntityKind::Class);
        assert_eq!(widget.name, "Widget");
        assert_eq!(widget.parent, None);
        assert_eq!(widget.modifiers, vec!["decorated"]);
        assert_eq!(&src[widget.name_span.start..widget.name_span.end], "Widget");
        assert_eq!(widget.line_span, LineSpan::new(1, 16));

        let ctor = &structure.entities[1];
        assert_eq!(ctor.kind, EntityKind::Constructor);
        assert_eq!(ctor.name, "__init__");
        assert_eq!(ctor.parent, Some(0));
        assert_eq!(ctor.modifiers, Vec::<String>::new());
        assert_eq!(&src[ctor.name_span.start..ctor.name_span.end], "__init__");
        assert_eq!(ctor.line_span, LineSpan::new(3, 4));

        let build = &structure.entities[2];
        assert_eq!(build.kind, EntityKind::Method);
        assert_eq!(build.name, "build");
        assert_eq!(build.parent, Some(0));
        assert_eq!(build.modifiers, vec!["staticmethod"]);

        let load = &structure.entities[3];
        assert_eq!(load.kind, EntityKind::Method);
        assert_eq!(load.name, "load");
        assert_eq!(load.parent, Some(0));
        assert_eq!(load.modifiers, vec!["async", "classmethod"]);

        let label = &structure.entities[4];
        assert_eq!(label.kind, EntityKind::Method);
        assert_eq!(label.name, "label");
        assert_eq!(label.parent, Some(0));
        assert_eq!(label.modifiers, vec!["property"]);

        assert_eq!(structure.relations.len(), 3);
        let bases: Vec<(&str, Option<usize>)> = structure
            .relations
            .iter()
            .map(|rel| {
                assert_eq!(rel.kind, RelationKind::Inherits);
                assert_eq!(src[rel.byte_span.start..rel.byte_span.end].trim(), rel.target.as_str());
                (rel.target.as_str(), rel.source)
            })
            .collect();
        assert_eq!(bases, vec![("Base", Some(0)), ("pkg.Mixin", Some(0)), ("Generic[T]", Some(0))]);
    }

    #[test]
    fn extracts_async_and_nested_functions_and_classes() {
        let src = "\
async def outer():
    def helper():
        pass

    class LocalBox:
        def __init__(self):
            def inner_fn():
                pass
        def run(self):
            pass

class Outer:
    class Inner:
        def ping(self):
            pass
";
        let structure = extract_admitted(src);
        let summary: Vec<(EntityKind, &str, Option<usize>, Vec<&str>)> = structure
            .entities
            .iter()
            .map(|e| {
                (
                    e.kind,
                    e.name.as_str(),
                    e.parent,
                    e.modifiers.iter().map(String::as_str).collect(),
                )
            })
            .collect();
        assert_eq!(
            summary,
            vec![
                (EntityKind::Function, "outer", None, vec!["async"]),
                (EntityKind::Function, "helper", Some(0), vec![]),
                (EntityKind::Class, "LocalBox", Some(0), vec![]),
                (EntityKind::Constructor, "__init__", Some(2), vec![]),
                (EntityKind::Function, "inner_fn", Some(3), vec![]),
                (EntityKind::Method, "run", Some(2), vec![]),
                (EntityKind::Class, "Outer", None, vec![]),
                (EntityKind::Class, "Inner", Some(6), vec![]),
                (EntityKind::Method, "ping", Some(7), vec![]),
            ]
        );
    }

    #[test]
    fn extracts_pep695_type_aliases_and_module_constants() {
        let src = "\
type Point[T] = tuple[T, T]
type UserId = int
Vector: TypeAlias = list[float]
Matrix: typing.TypeAlias = list[Vector]
MAX_RETRIES = 3
API_V2: int = 2
A = 1
__ = 2
lowercase = 3
CamelCase = 4

def fn_scope():
    LOCAL_CONST = 99
    LOCAL_ANN: int = 100
";
        let structure = extract_admitted(src);
        let summary: Vec<(EntityKind, &str, Option<usize>)> = structure
            .entities
            .iter()
            .map(|e| {
                assert_eq!(&src[e.name_span.start..e.name_span.end], e.name.as_str());
                (e.kind, e.name.as_str(), e.parent)
            })
            .collect();
        assert_eq!(
            summary,
            vec![
                (EntityKind::TypeAlias, "Point", None),
                (EntityKind::TypeAlias, "UserId", None),
                (EntityKind::TypeAlias, "Vector", None),
                (EntityKind::TypeAlias, "Matrix", None),
                (EntityKind::Constant, "MAX_RETRIES", None),
                (EntityKind::Constant, "API_V2", None),
                (EntityKind::Function, "fn_scope", None),
            ]
        );
    }

    #[test]
    fn extracts_imports_and_relative_imports() {
        let src = "\
import os, sys as system
from pathlib import Path, PurePath as PP
from collections.abc import *
from .utils import helper
from ..pkg import *
from . import sibling

def lazy():
    import json
";
        let structure = extract_admitted(src);
        assert_eq!(structure.entities.len(), 1);
        let imports: Vec<(Option<usize>, &str)> = structure
            .relations
            .iter()
            .map(|rel| {
                assert_eq!(rel.kind, RelationKind::Imports);
                assert!(rel.byte_span.start < rel.byte_span.end);
                (rel.source, rel.target.as_str())
            })
            .collect();
        assert_eq!(
            imports,
            vec![
                (None, "os"),
                (None, "sys"),
                (None, "pathlib.Path"),
                (None, "pathlib.PurePath"),
                (None, "collections.abc"),
                (None, ".utils.helper"),
                (None, "..pkg"),
                (None, ".sibling"),
                (Some(0), "json"),
            ]
        );
    }

    #[test]
    fn rejects_non_utf8_source_as_unsupported() {
        let outcome = PythonExtractor.extract(
            StructureLanguage::Python,
            &[0xff, 0xfe, b'x'],
            &ExtractionLimits::default(),
        );
        assert!(matches!(outcome, FileOutcome::Unsupported(_)), "got {outcome:?}");
    }

    #[test]
    fn reports_syntax_error_as_parse_error() {
        let outcome = PythonExtractor.extract(
            StructureLanguage::Python,
            b"def broken(:\n    pass\n",
            &ExtractionLimits::default(),
        );
        assert!(matches!(outcome, FileOutcome::ParseError(_)), "got {outcome:?}");
    }

    #[test]
    fn enforces_per_file_limits_as_capped() {
        let src = b"def a(): pass\ndef b(): pass\ndef c(): pass\n";
        let entity_capped = PythonExtractor.extract(
            StructureLanguage::Python,
            src,
            &ExtractionLimits::default().with_per_file_limits(2, 10),
        );
        assert!(matches!(entity_capped, FileOutcome::Capped(_)), "got {entity_capped:?}");

        let rel_src = b"import os, sys, json\n";
        let relation_capped = PythonExtractor.extract(
            StructureLanguage::Python,
            rel_src,
            &ExtractionLimits::default().with_per_file_limits(10, 2),
        );
        assert!(matches!(relation_capped, FileOutcome::Capped(_)), "got {relation_capped:?}");

        let size_capped = PythonExtractor.extract(
            StructureLanguage::Python,
            src,
            &ExtractionLimits::default().with_max_file_bytes(10),
        );
        assert!(matches!(size_capped, FileOutcome::Capped(_)), "got {size_capped:?}");
    }

    #[test]
    fn short_circuits_multiplicative_import_from_expansion() {
        let mut src = String::from("from ");
        src.push_str(&".".repeat(4096));
        src.push_str("pkg import ");
        for i in 0..1500 {
            if i > 0 {
                src.push_str(", ");
            }
            src.push('a');
        }
        src.push('\n');
        let outcome = PythonExtractor.extract(
            StructureLanguage::Python,
            src.as_bytes(),
            &ExtractionLimits::default(),
        );
        assert!(matches!(outcome, FileOutcome::Capped(_)), "got {outcome:?}");
    }

    #[test]
    fn caps_deeply_nested_expressions_and_indentation_before_parsing() {
        let nested = format!("x = {}1{}\n", "(".repeat(600), ")".repeat(600));
        let outcome = PythonExtractor.extract(
            StructureLanguage::Python,
            nested.as_bytes(),
            &ExtractionLimits::default(),
        );
        assert!(matches!(outcome, FileOutcome::Capped(_)), "got {outcome:?}");

        let mut deep_indent = String::new();
        for level in 0..200 {
            deep_indent.push_str(&"  ".repeat(level));
            deep_indent.push_str("if True:\n");
        }
        deep_indent.push_str(&"  ".repeat(200));
        deep_indent.push_str("pass\n");
        let indent_outcome = PythonExtractor.extract(
            StructureLanguage::Python,
            deep_indent.as_bytes(),
            &ExtractionLimits::default(),
        );
        assert!(matches!(indent_outcome, FileOutcome::Capped(_)), "got {indent_outcome:?}");
    }
}
