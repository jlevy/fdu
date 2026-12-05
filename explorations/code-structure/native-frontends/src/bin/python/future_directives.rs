//! Compiler-admission rules for Python 3.12 future directives in written aliases.

use ruff_python_ast::statement_visitor::{StatementVisitor, walk_stmt};
use ruff_python_ast::token::TokenKind;
use ruff_python_ast::{Expr, Mod, PythonVersion, Stmt};
use ruff_python_parser::{ParseOptions, Parsed, parse_unchecked};
use ruff_text_size::Ranged;

pub(super) fn check_and_apply(
    source: &str,
    parsed: Parsed<Mod>,
    options: ParseOptions,
) -> Result<Parsed<Mod>, String> {
    let Mod::Module(module) = parsed.syntax() else {
        return Err("expected a Python module".into());
    };
    let mut body = module.body.as_slice();
    if matches!(body.first(), Some(Stmt::Expr(stmt)) if matches!(stmt.value.as_ref(), Expr::StringLiteral(_)))
    {
        body = &body[1..];
    }
    let mut barry = false;
    while let Some((Stmt::ImportFrom(stmt), rest)) = body.split_first() {
        if !stmt.is_future_import(PythonVersion::PY312) {
            break;
        }
        for alias in &stmt.names {
            match alias.name.as_str() {
                "nested_scopes" | "generators" | "division" | "absolute_import"
                | "with_statement" | "print_function" | "unicode_literals" | "generator_stop"
                | "annotations" => {}
                // CPython 3.12 validates relative future imports but
                // enables the alternate operator only for absolute imports.
                "barry_as_FLUFL" => barry |= stmt.level == 0,
                name => return Err(format!("unsupported future feature {name}")),
            }
        }
        body = rest;
    }
    let mut misplaced = MisplacedFuture(false);
    misplaced.visit_body(body);
    if misplaced.0 {
        return Err("future imports must precede ordinary statements".into());
    }
    if !barry {
        return Ok(parsed);
    }
    if parsed.tokens().iter().any(|token| token.kind() == TokenKind::NotEqual) {
        return Err("Barry future directive requires <> instead of !=".into());
    }
    let replacements: Vec<_> = parsed
        .tokens()
        .windows(2)
        .filter_map(|tokens| {
            let [left, right] = tokens else { unreachable!() };
            (left.kind() == TokenKind::Less
                && right.kind() == TokenKind::Greater
                && left.end() == right.start())
            .then_some(usize::from(left.start()))
        })
        .collect();
    if replacements.is_empty() {
        return Ok(parsed);
    }
    // Adapt only Ruff's comparison tokens. Equal-width replacements let the alias
    // projection use the original bytes for every name, owner and RHS span.
    let mut adapted = source.to_owned();
    for start in replacements {
        adapted.replace_range(start..start + 2, "!=");
    }
    Ok(parse_unchecked(&adapted, options))
}

struct MisplacedFuture(bool);

impl<'a> StatementVisitor<'a> for MisplacedFuture {
    fn visit_stmt(&mut self, stmt: &'a Stmt) {
        if let Stmt::ImportFrom(import) = stmt
            && import.is_future_import(PythonVersion::PY312)
        {
            self.0 = true;
        }
        if !self.0 {
            walk_stmt(self, stmt);
        }
    }
}
