//! Written direct calls named require in source admitted as CommonJS.

use std::{ffi::OsStr, io, path::Path};

use oxc_allocator::Allocator;
use oxc_ast::ast::{Argument, CallExpression, Expression};
use oxc_ast_visit::{Visit, walk};
use oxc_span::{GetSpan, SourceType, Span};
use serde::Serialize;

use super::{ImportSpecifier, parse_as};

#[derive(Debug, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum Request<'source> {
    Quoted { span: (u32, u32), raw: &'source str, specifier: ImportSpecifier },
    Spread { span: (u32, u32) },
    Expression { span: (u32, u32) },
    Missing,
}

#[derive(Debug, Serialize)]
pub(super) struct RequireCall<'source> {
    call: (u32, u32),
    callee: (u32, u32),
    optional: bool,
    arguments: usize,
    request: Request<'source>,
}

fn offsets(span: Span) -> (u32, u32) {
    (span.start, span.end)
}

fn request<'source>(
    source: &'source str,
    argument: Option<&Argument<'_>>,
) -> io::Result<Request<'source>> {
    let Some(argument) = argument else {
        return Ok(Request::Missing);
    };
    let Some(expression) = argument.as_expression() else {
        return Ok(Request::Spread { span: offsets(argument.span()) });
    };
    let expression = expression.without_parentheses();
    let span = offsets(expression.span());
    if let Expression::StringLiteral(literal) = expression {
        let raw = source.get(span.0 as usize..span.1 as usize).ok_or_else(|| {
            io::Error::new(io::ErrorKind::InvalidData, "argument range is outside the source")
        })?;
        Ok(Request::Quoted { span, raw, specifier: ImportSpecifier::from_literal(literal)? })
    } else {
        Ok(Request::Expression { span })
    }
}

struct Collector<'source> {
    source: &'source str,
    calls: Vec<RequireCall<'source>>,
    error: Option<io::Error>,
}

impl<'ast> Visit<'ast> for Collector<'_> {
    fn visit_call_expression(&mut self, call: &CallExpression<'ast>) {
        if self.error.is_some() {
            return;
        }
        let callee = call.callee.without_parentheses();
        if matches!(callee, Expression::Identifier(identifier) if identifier.name == "require") {
            match request(self.source, call.arguments.first()) {
                Ok(request) => self.calls.push(RequireCall {
                    call: offsets(call.span),
                    callee: offsets(callee.span()),
                    optional: call.optional,
                    arguments: call.arguments.len(),
                    request,
                }),
                Err(error) => self.error = Some(error),
            }
        }
        walk::walk_call_expression(self, call);
    }
}

pub(super) fn project<'source>(
    source: &'source str,
    path: &Path,
) -> io::Result<Vec<RequireCall<'source>>> {
    if !matches!(path.extension().and_then(OsStr::to_str), Some("js" | "cjs")) {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "expected CommonJS source"));
    }
    let allocator = Allocator::default();
    let program = parse_as(&allocator, source, SourceType::cjs())?;
    let mut collector = Collector { source, calls: Vec::new(), error: None };
    collector.visit_program(&program);
    if let Some(error) = collector.error {
        return Err(error);
    }
    collector.calls.sort_unstable_by_key(|call| call.call);
    Ok(collector.calls)
}
