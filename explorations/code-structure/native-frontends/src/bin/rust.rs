//! Independent Syn function envelopes and opt-in authored type aliases, without expansion.

use std::collections::BTreeMap;
use std::io::{self, Read as _, Write as _};
use std::process::ExitCode;

use proc_macro2::{Delimiter, Span, TokenStream, TokenTree};
use serde::Serialize;
use syn::spanned::Spanned as _;
use syn::visit::{self, Visit};

#[path = "rust/type_aliases.rs"]
mod type_aliases;

type Range = [usize; 2];

#[derive(Clone, Serialize)]
struct Owner {
    kind: &'static str,
    span: Range,
}

#[derive(Serialize)]
struct Function<'source> {
    kind: &'static str,
    name: &'source str,
    raw: bool,
    item: Range,
    name_span: Range,
    parameters: Range,
    body: Option<Range>,
    semicolon: Option<Range>,
    owner: Owner,
}

struct Functions<'source> {
    source: &'source str,
    prefix: usize,
    owner: Owner,
    records: Vec<Function<'source>>,
    error: Option<String>,
    attached_comments: BTreeMap<usize, usize>,
}

impl<'source> Functions<'source> {
    fn range(&self, span: Span) -> Result<Range, String> {
        let range = span.byte_range();
        let start = self.prefix.checked_add(range.start).ok_or("span overflow")?;
        let end = self.prefix.checked_add(range.end).ok_or("span overflow")?;
        self.source.get(start..end).ok_or("span is outside original UTF-8")?;
        Ok([start, end])
    }

    fn item_range(&self, span: Span) -> Result<Range, String> {
        let mut range = self.range(span)?;
        if let Some(&start) = self.attached_comments.get(&range[0]) {
            range[0] = start;
        }
        Ok(range)
    }

    fn function(
        &self,
        span: Span,
        signature: &syn::Signature,
        body: Option<&syn::Block>,
        semicolon: Option<&syn::token::Semi>,
        kind: &'static str,
    ) -> Result<Function<'source>, String> {
        let item = self.item_range(span)?;
        let mut name_span = self.range(signature.ident.span())?;
        let raw = self.source[name_span[0]..name_span[1]].starts_with("r#");
        if raw {
            name_span[0] += 2;
        }
        let parameters = self.range(signature.paren_token.span.join())?;
        let body = body.map(|block| self.range(block.brace_token.span.join())).transpose()?;
        let semicolon = semicolon.map(|token| self.range(token.span())).transpose()?;
        let ending = match (body, semicolon) {
            (Some(range), None) | (None, Some(range)) => range,
            _ => return Err("function must have exactly one body or semicolon".into()),
        };
        if !(self.owner.span[0] <= item[0]
            && item[0] <= name_span[0]
            && name_span[0] < name_span[1]
            && name_span[1] <= parameters[0]
            && parameters[0] < parameters[1]
            && parameters[1] <= ending[0]
            && ending[0] < ending[1]
            && ending[1] == item[1]
            && item[1] <= self.owner.span[1])
        {
            return Err("function ranges are not ordered within their lexical owner".into());
        }
        Ok(Function {
            kind,
            name: &self.source[name_span[0]..name_span[1]],
            raw,
            item,
            name_span,
            parameters,
            body,
            semicolon,
            owner: self.owner.clone(),
        })
    }

    fn record(&mut self, value: Result<Function<'source>, String>) {
        match value {
            Ok(record) => self.records.push(record),
            Err(error) => self.error = Some(error),
        }
    }

    fn scope(&mut self, kind: &'static str, span: Span, walk: impl FnOnce(&mut Self)) {
        if self.error.is_some() {
            return;
        }
        match self.item_range(span) {
            Ok(span) => {
                let previous = std::mem::replace(&mut self.owner, Owner { kind, span });
                walk(self);
                self.owner = previous;
            }
            Err(error) => self.error = Some(error),
        }
    }
}

/// Match the documented syntax-envelope trivia convention without treating source
/// substrings inside literals or macro groups as comments. Native token spans delimit
/// genuine trivia gaps; only those gaps need this small comment attachment pass.
fn attached_comments(source: &str, prefix: usize) -> Result<BTreeMap<usize, usize>, String> {
    fn token_ranges(tokens: TokenStream, ranges: &mut Vec<std::ops::Range<usize>>) {
        for token in tokens {
            if let TokenTree::Group(group) = token {
                if group.delimiter() != Delimiter::None {
                    ranges.push(group.span_open().byte_range());
                    ranges.push(group.span_close().byte_range());
                }
                token_ranges(group.stream(), ranges);
            } else {
                ranges.push(token.span().byte_range());
            }
        }
    }
    let tokens = source[prefix..].parse::<TokenStream>().map_err(|error| error.to_string())?;
    let mut ranges = Vec::new();
    token_ranges(tokens, &mut ranges);
    ranges.sort_unstable_by_key(|range| range.start);
    let mut previous = 0;
    let mut attached = BTreeMap::new();
    for range in ranges {
        if range.start > previous {
            let gap = &source[prefix + previous..prefix + range.start];
            if let Some(start) = attached_comment_start(gap)? {
                attached.insert(prefix + range.start, prefix + previous + start);
            }
        }
        previous = previous.max(range.end);
    }
    Ok(attached)
}

fn attached_comment_start(gap: &str) -> Result<Option<usize>, String> {
    let bytes = gap.as_bytes();
    let mut cursor = 0;
    let mut attached = None;
    while cursor < bytes.len() {
        let start = cursor;
        if gap[cursor..].starts_with("//") {
            cursor = gap[cursor..].find('\n').map_or(bytes.len(), |end| cursor + end);
            attached.get_or_insert(start);
        } else if gap[cursor..].starts_with("/*") {
            cursor += 2;
            let mut depth = 1;
            while cursor < bytes.len() && depth != 0 {
                if bytes[cursor..].starts_with(b"/*") {
                    depth += 1;
                    cursor += 2;
                } else if bytes[cursor..].starts_with(b"*/") {
                    depth -= 1;
                    cursor += 2;
                } else {
                    cursor += 1;
                }
            }
            if depth != 0 {
                return Err("unterminated comment in native token gap".into());
            }
            attached.get_or_insert(start);
        } else {
            for character in gap[cursor..].chars().take_while(|character| character.is_whitespace())
            {
                cursor += character.len_utf8();
            }
            if cursor == start {
                return Err("native token gap contains non-trivia".into());
            }
            // This is the pinned syntax-node attachment boundary, not a general
            // blank-line definition: CRLF and indented empty lines remain attached.
            if gap[start..cursor].contains("\n\n") {
                attached = None;
            }
        }
    }
    Ok(attached)
}

impl<'ast> Visit<'ast> for Functions<'_> {
    fn visit_item_fn(&mut self, node: &'ast syn::ItemFn) {
        self.record(self.function(node.span(), &node.sig, Some(&node.block), None, "function"));
        self.scope("FN", node.span(), |this| visit::visit_item_fn(this, node));
    }

    fn visit_impl_item_fn(&mut self, node: &'ast syn::ImplItemFn) {
        self.record(self.function(node.span(), &node.sig, Some(&node.block), None, "method"));
        self.scope("FN", node.span(), |this| visit::visit_impl_item_fn(this, node));
    }

    fn visit_trait_item_fn(&mut self, node: &'ast syn::TraitItemFn) {
        self.record(self.function(
            node.span(),
            &node.sig,
            node.default.as_ref(),
            node.semi_token.as_ref(),
            "method",
        ));
        self.scope("FN", node.span(), |this| visit::visit_trait_item_fn(this, node));
    }

    fn visit_foreign_item_fn(&mut self, node: &'ast syn::ForeignItemFn) {
        self.record(self.function(
            node.span(),
            &node.sig,
            None,
            Some(&node.semi_token),
            "function",
        ));
        self.scope("FN", node.span(), |this| visit::visit_foreign_item_fn(this, node));
    }

    fn visit_item_mod(&mut self, node: &'ast syn::ItemMod) {
        self.scope("MODULE", node.span(), |this| visit::visit_item_mod(this, node));
    }

    fn visit_item_impl(&mut self, node: &'ast syn::ItemImpl) {
        self.scope("IMPL", node.span(), |this| visit::visit_item_impl(this, node));
    }

    fn visit_item_trait(&mut self, node: &'ast syn::ItemTrait) {
        self.scope("TRAIT", node.span(), |this| visit::visit_item_trait(this, node));
    }

    // Syn retains certain unmodelled syntax as Verbatim. Refuse the whole source
    // instead of silently omitting functions from syntax this visitor cannot inspect.
    fn visit_item(&mut self, node: &'ast syn::Item) {
        if matches!(node, syn::Item::Verbatim(_)) {
            self.error = Some("unmodelled item syntax".into());
        } else {
            visit::visit_item(self, node);
        }
    }

    fn visit_impl_item(&mut self, node: &'ast syn::ImplItem) {
        if matches!(node, syn::ImplItem::Verbatim(_)) {
            self.error = Some("unmodelled impl item syntax".into());
        } else {
            visit::visit_impl_item(self, node);
        }
    }

    fn visit_trait_item(&mut self, node: &'ast syn::TraitItem) {
        if matches!(node, syn::TraitItem::Verbatim(_)) {
            self.error = Some("unmodelled trait item syntax".into());
        } else {
            visit::visit_trait_item(self, node);
        }
    }

    fn visit_foreign_item(&mut self, node: &'ast syn::ForeignItem) {
        if matches!(node, syn::ForeignItem::Verbatim(_)) {
            self.error = Some("unmodelled foreign item syntax".into());
        } else {
            visit::visit_foreign_item(self, node);
        }
    }

    fn visit_expr(&mut self, node: &'ast syn::Expr) {
        if matches!(node, syn::Expr::Verbatim(_)) {
            self.error = Some("unmodelled expression syntax".into());
        } else {
            visit::visit_expr(self, node);
        }
    }

    fn visit_type(&mut self, node: &'ast syn::Type) {
        if matches!(node, syn::Type::Verbatim(_)) {
            self.error = Some("unmodelled type syntax".into());
        } else {
            visit::visit_type(self, node);
        }
    }

    fn visit_pat(&mut self, node: &'ast syn::Pat) {
        if matches!(node, syn::Pat::Verbatim(_)) {
            self.error = Some("unmodelled pattern syntax".into());
        } else {
            visit::visit_pat(self, node);
        }
    }
}

fn project(source: &str) -> Result<Vec<Function<'_>>, String> {
    let file = syn::parse_file(source).map_err(|error| error.to_string())?;
    // parse_file removes the BOM and shebang before constructing spans. The
    // newline after the shebang remains; translate only the stripped prefix.
    let prefix = if source.starts_with('\u{feff}') { 3 } else { 0 }
        + file.shebang.as_ref().map_or(0, String::len);
    let mut visitor = Functions {
        source,
        prefix,
        owner: Owner { kind: "SOURCE_FILE", span: [0, source.len()] },
        records: Vec::new(),
        error: None,
        attached_comments: attached_comments(source, prefix)?,
    };
    visitor.visit_file(&file);
    if let Some(error) = visitor.error {
        return Err(error);
    }
    visitor.records.sort_unstable_by_key(|record| record.item[0]);
    Ok(visitor.records)
}

#[derive(Serialize)]
#[serde(untagged)]
enum Records<'source> {
    Functions(Vec<Function<'source>>),
    TypeAliases(Vec<type_aliases::TypeAlias<'source>>),
}

fn main() -> ExitCode {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    let aliases = match args.as_slice() {
        [input] if input == "--stdin" => false,
        [mode, input] if mode == "--type-aliases" && input == "--stdin" => true,
        _ => {
            eprintln!("usage: rust-probe [--type-aliases] --stdin");
            return ExitCode::FAILURE;
        }
    };
    let mut source = String::new();
    let result =
        io::stdin().read_to_string(&mut source).map_err(|e| e.to_string()).and_then(|_| {
            if aliases {
                type_aliases::project(&source).map(Records::TypeAliases)
            } else {
                project(&source).map(Records::Functions)
            }
        });
    match result {
        Ok(records) => {
            let mut output = io::stdout().lock();
            match serde_json::to_writer(&mut output, &records)
                .map_err(io::Error::other)
                .and_then(|()| writeln!(output))
            {
                Ok(()) => ExitCode::SUCCESS,
                Err(error) => {
                    eprintln!("Rust probe output failed: {error}");
                    ExitCode::FAILURE
                }
            }
        }
        Err(error) => {
            eprintln!("Rust probe refused source: {error}");
            ExitCode::from(2)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_independent_hand_labelled_envelopes_and_refuses_malformed_whole_files() {
        let fixtures: serde_json::Value = serde_json::from_str(include_str!(
            "../../../fixtures/rust-native/function-records.expected.json"
        ))
        .unwrap();
        for case in fixtures["cases"].as_array().unwrap() {
            let source = case["source"].as_str().unwrap();
            if case["status"] == "accepted" {
                assert_eq!(
                    serde_json::to_value(project(source).unwrap()).unwrap(),
                    case["records"],
                    "{}",
                    case["id"]
                );
            } else {
                assert!(project(source).is_err(), "{}", case["id"]);
            }
        }
    }

    #[test]
    fn preserves_original_bom_shebang_crlf_and_large_item_coordinates() {
        let prefix = "\u{feff}#!/usr/bin/env rust-script\r\n";
        let source =
            format!("{prefix}fn café() {{ /* {} */ fn nested() {{}} }}\r\n", "x".repeat(5000));
        let records = project(&source).unwrap();
        assert_eq!(records.len(), 2);
        assert_eq!(records[0].item, [prefix.len(), source.len() - 2]);
        assert_eq!(records[0].owner.span, [0, source.len()]);
        assert_eq!(records[1].owner.span, records[0].item);
        for record in &records {
            assert_eq!(&source[record.name_span[0]..record.name_span[1]], record.name);
            assert_eq!(&source[record.parameters[0]..record.parameters[1]], "()");
        }
    }

    #[test]
    fn matches_pinned_native_trivia_envelopes_without_attaching_literal_contents() {
        // Independently checked with rust-analyzer 0.3.3049 and rustfmt 1.11.0.
        for (source, start) in [
            ("// attached\nfn f() {}", 0),
            ("// separate\n\nfn f() {}", 13),
            ("// separate\n  \nfn f() {}", 0),
            ("// separate\r\n\r\nfn f() {}", 0),
            ("/* attached */\nfn f() {}", 0),
            ("/* separate */\n\nfn f() {}", 16),
            ("//! module\n// attached\nfn f() {}", 11),
            ("/// docs\n\nfn f() {}", 0),
            ("/// docs\n\n// attached\nfn f() {}", 0),
            ("// separate\n\n// attached\nfn f() {}", 13),
            ("// attached\n#[inline]\nfn f() {}", 0),
        ] {
            let records = project(source).unwrap();
            assert_eq!(records.len(), 1);
            assert_eq!(records[0].item, [start, source.len()], "{source}");
        }
        let source = "const TEXT: &str = r#\"/* fn fake() {} */\"#; fn f() {}";
        let records = project(source).unwrap();
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].item[0], source.find("fn f()").unwrap());
    }
}
