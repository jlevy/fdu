//! Original written PEP 695 aliases, independent of inferred assignment aliases.

use ruff_python_ast::token::{Token, TokenKind};
use ruff_python_ast::visitor::{Visitor, walk_expr};
use ruff_python_ast::{Expr, StmtTypeAlias};
use ruff_text_size::{Ranged, TextRange};

use super::{TypeAliasRecord, written};

// PEP 695 annotation scopes reset these permissions even inside async or
// generator functions. Generator expressions allow await in their implicit inner
// scope. Lambda defaults use the outer scope; bodies use their own.
#[derive(Default)]
struct AnnotationScope {
    invalid: bool,
    allow_await: bool,
}

impl<'ast> Visitor<'ast> for AnnotationScope {
    fn visit_expr(&mut self, expression: &'ast Expr) {
        match expression {
            Expr::Await(await_expression) => {
                if !self.allow_await {
                    self.invalid = true;
                }
                self.visit_expr(&await_expression.value);
            }
            Expr::Yield(_) | Expr::YieldFrom(_) | Expr::Named(_) => self.invalid = true,
            Expr::Generator(generator) => {
                let outer_await = self.allow_await;
                for comprehension in &generator.generators {
                    // Only the first iterable runs in the enclosing scope. The
                    // filters, later iterables and element run inside the generator.
                    self.visit_expr(&comprehension.iter);
                    self.allow_await = true;
                    self.visit_expr(&comprehension.target);
                    for condition in &comprehension.ifs {
                        self.visit_expr(condition);
                    }
                }
                self.visit_expr(&generator.elt);
                self.allow_await = outer_await;
            }
            Expr::Lambda(lambda) => {
                if let Some(parameters) = lambda.parameters.as_deref() {
                    for parameter in parameters.iter_non_variadic_params() {
                        if let Some(default) = parameter.default() {
                            self.visit_expr(default);
                        }
                    }
                }
            }
            _ => walk_expr(self, expression),
        }
    }
}

pub(super) fn record<'source>(
    source: &'source str,
    alias: &StmtTypeAlias,
    tokens: &[Token],
    parent: Option<u32>,
) -> Result<TypeAliasRecord<'source>, &'static str> {
    let mut scope = AnnotationScope::default();
    scope.visit_expr(&alias.value);
    if let Some(parameters) = alias.type_params.as_deref() {
        scope.visit_type_params(parameters);
    }
    if scope.invalid {
        return Err("forbidden expression in type alias annotation scope");
    }
    let Expr::Name(name) = alias.name.as_ref() else {
        return Err("type alias has no written identifier");
    };
    let start = alias.start();
    let first = tokens.partition_point(|token| token.start() < start);
    if !tokens[first..]
        .iter()
        .take_while(|token| token.start() == start)
        .any(|token| token.kind() == TokenKind::Type)
    {
        return Err("type alias has no defining soft keyword");
    }
    let header_end = alias.type_params.as_deref().map_or(name.end(), Ranged::end);
    let header = tokens.partition_point(|token| token.start() < header_end);
    let equal = tokens[header..]
        .iter()
        .position(|token| token.kind() == TokenKind::Equal)
        .map(|index| header + index)
        .ok_or("type alias has no assignment token")?;
    let rhs = tokens[equal + 1..]
        .iter()
        .find(|token| !token.kind().is_trivia())
        .ok_or("type alias has no written RHS")?;
    let value = alias.value.range();
    if !(start < name.start()
        && name.start() < name.end()
        && header_end <= tokens[equal].start()
        && tokens[equal].end() <= rhs.start()
        && rhs.start() <= value.start()
        && value.start() < value.end()
        && value.end() <= alias.end())
    {
        return Err("inconsistent type alias byte ranges");
    }
    // The statement ends before a separator/comment. Starting at the first RHS
    // token keeps outer grouping and its internal trivia, unlike the AST value.
    written(source, alias.range)?;
    written(source, TextRange::new(rhs.start(), alias.end()))?;
    Ok((
        "type_alias",
        written(source, name.range)?,
        parent,
        (start.to_u32(), alias.end().to_u32()),
        (name.start().to_u32(), name.end().to_u32()),
        (rhs.start().to_u32(), alias.end().to_u32()),
    ))
}

#[cfg(test)]
mod tests {
    use super::super::{Projection, Records, collect};

    #[test]
    fn preserves_written_grouping_unicode_soft_names_and_lexical_owners() {
        let source = "\u{feff}# café\r\n@decorate\r\nclass Outer:\r\n    type type[T] = (\r\n        list[T] # comment\r\n    ); type K = int\r\n    async def method(self):\r\n        if True:\r\n            type é = tuple[int]\r\n";
        let Records::TypeAliases(rows) = collect(source, Projection::TypeAliases).unwrap() else {
            panic!("alias projection");
        };
        assert_eq!(rows.len(), 3);
        assert_eq!(rows.iter().map(|row| row.1).collect::<Vec<_>>(), ["type", "K", "é"]);
        assert_eq!(rows[0].2, Some(source.find("class Outer").unwrap() as u32));
        assert_eq!(rows[1].2, rows[0].2);
        assert_eq!(rows[2].2, Some(source.find("async def").unwrap() as u32));
        for row in rows {
            let text = |span: (u32, u32)| &source[span.0 as usize..span.1 as usize];
            assert_eq!(text(row.4), row.1);
            assert!(text(row.3).starts_with("type "));
            assert!(!text(row.3).ends_with(';'));
            if row.1 == "type" {
                assert!(text(row.5).starts_with("(\r\n"));
            }
        }
    }

    #[test]
    fn assignments_annotations_strings_and_empty_sources_are_zero_aliases() {
        for source in ["", "type = int\nAlias: TypeAlias = int\ntext = 'type Fake = int'\n"] {
            let Records::TypeAliases(rows) = collect(source, Projection::TypeAliases).unwrap()
            else {
                panic!("alias projection");
            };
            assert!(rows.is_empty());
        }
    }

    #[test]
    fn rejects_the_whole_source_and_python_313_defaults() {
        for source in
            ["type Good = int\nif )\n", "type New[T = int] = list[T]\n", "type Missing =\n"]
        {
            assert!(collect(source, Projection::TypeAliases).is_err());
        }
    }
}
