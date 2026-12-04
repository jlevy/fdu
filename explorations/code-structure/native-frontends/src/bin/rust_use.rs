//! Original authored use leaves, without macro expansion or target resolution.

use std::io::{self, Read as _, Write as _};
use std::process::ExitCode;

use proc_macro2::Span;
use serde::Serialize;
use syn::spanned::Spanned as _;
use syn::visit::{self, Visit};

type Range = [usize; 2];

#[derive(Clone, Serialize)]
struct Fragment<'source> {
    text: &'source str,
    span: Range,
}

#[derive(Serialize)]
struct Leaf<'source> {
    kind: &'static str,
    use_span: Range,
    visibility: Option<Fragment<'source>>,
    absolute: Option<Range>,
    leaf_span: Range,
    local_path_span: Range,
    path: Vec<Fragment<'source>>,
    name: Fragment<'source>,
    alias: Option<Fragment<'source>>,
}

struct Uses<'source> {
    source: &'source str,
    prefix: usize,
    leaves: Vec<Leaf<'source>>,
    error: Option<String>,
}

impl<'source> Uses<'source> {
    fn range(&self, span: Span) -> Result<Range, String> {
        let span = span.byte_range();
        let start = self.prefix.checked_add(span.start).ok_or("span overflow")?;
        let end = self.prefix.checked_add(span.end).ok_or("span overflow")?;
        self.source.get(start..end).ok_or("span outside original UTF-8")?;
        Ok([start, end])
    }

    fn fragment(&self, span: Span) -> Result<Fragment<'source>, String> {
        let span = self.range(span)?;
        Ok(Fragment { text: &self.source[span[0]..span[1]], span })
    }

    fn item(&mut self, item: &syn::ItemUse) -> Result<(), String> {
        let use_span =
            [self.range(item.use_token.span())?[0], self.range(item.semi_token.span())?[1]];
        let visibility = match &item.vis {
            syn::Visibility::Inherited => None,
            visibility => Some(self.fragment(visibility.span())?),
        };
        let absolute =
            item.leading_colon.as_ref().map(|token| self.range(token.span())).transpose()?;
        let mut path = Vec::new();
        let start = absolute.map_or(self.range(item.tree.span())?[0], |span| span[0]);
        self.tree(&item.tree, start, &mut path, use_span, &visibility, absolute)
    }

    fn tree(
        &mut self,
        tree: &syn::UseTree,
        start: usize,
        path: &mut Vec<Fragment<'source>>,
        use_span: Range,
        visibility: &Option<Fragment<'source>>,
        absolute: Option<Range>,
    ) -> Result<(), String> {
        match tree {
            syn::UseTree::Path(node) => {
                path.push(self.fragment(node.ident.span())?);
                self.tree(&node.tree, start, path, use_span, visibility, absolute)?;
                path.pop();
            }
            syn::UseTree::Group(node) => {
                for child in &node.items {
                    self.tree(
                        child,
                        self.range(child.span())?[0],
                        path,
                        use_span,
                        visibility,
                        absolute,
                    )?;
                }
            }
            _ => {
                let (name, alias) = match tree {
                    syn::UseTree::Name(node) => (self.fragment(node.ident.span())?, None),
                    syn::UseTree::Rename(node) => (
                        self.fragment(node.ident.span())?,
                        Some(self.fragment(node.rename.span())?),
                    ),
                    syn::UseTree::Glob(node) => (self.fragment(node.star_token.span())?, None),
                    _ => unreachable!("paths and groups handled above"),
                };
                let leaf_span = [start, self.range(tree.span())?[1]];
                let local_path_span = [start, name.span[1]];
                if !(use_span[0] < start
                    && start <= name.span[0]
                    && name.span[0] < name.span[1]
                    && name.span[1] <= leaf_span[1]
                    && leaf_span[1] < use_span[1])
                {
                    return Err("use leaf is outside its original directive".into());
                }
                let mut full_path = path.clone();
                full_path.push(name.clone());
                self.leaves.push(Leaf {
                    kind: match name.text {
                        "self" => "self",
                        "*" => "glob",
                        _ => "named",
                    },
                    use_span,
                    visibility: visibility.clone(),
                    absolute,
                    leaf_span,
                    local_path_span,
                    path: full_path,
                    name,
                    alias,
                });
            }
        }
        Ok(())
    }
}

impl<'ast> Visit<'ast> for Uses<'_> {
    fn visit_item_use(&mut self, node: &'ast syn::ItemUse) {
        if self.error.is_none()
            && let Err(error) = self.item(node)
        {
            self.error = Some(error);
        }
    }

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

fn project(source: &str) -> Result<Vec<Leaf<'_>>, String> {
    let file = syn::parse_file(source).map_err(|error| error.to_string())?;
    let prefix = if source.starts_with('\u{feff}') { 3 } else { 0 }
        + file.shebang.as_ref().map_or(0, String::len);
    let mut visitor = Uses { source, prefix, leaves: Vec::new(), error: None };
    visitor.visit_file(&file);
    if let Some(error) = visitor.error {
        return Err(error);
    }
    visitor.leaves.sort_unstable_by_key(|leaf| leaf.leaf_span[0]);
    Ok(visitor.leaves)
}

fn main() -> ExitCode {
    if std::env::args().skip(1).collect::<Vec<_>>() != ["--stdin"] {
        eprintln!("usage: rust-use-probe --stdin");
        return ExitCode::FAILURE;
    }
    let mut source = String::new();
    let result = io::stdin()
        .read_to_string(&mut source)
        .map_err(|e| e.to_string())
        .and_then(|_| project(&source));
    match result {
        Ok(leaves) => {
            let mut output = io::stdout().lock();
            match serde_json::to_writer(&mut output, &leaves)
                .map_err(io::Error::other)
                .and_then(|()| writeln!(output))
            {
                Ok(()) => ExitCode::SUCCESS,
                Err(error) => {
                    eprintln!("Rust use output failed: {error}");
                    ExitCode::FAILURE
                }
            }
        }
        Err(error) => {
            eprintln!("Rust use probe refused source: {error}");
            ExitCode::from(2)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_independent_hand_labelled_use_facts() {
        let fixtures: serde_json::Value = serde_json::from_str(include_str!(
            "../../../fixtures/rust-native/use-records.expected.json"
        ))
        .unwrap();
        for case in fixtures["cases"].as_array().unwrap() {
            let result = project(case["source"].as_str().unwrap());
            if case["status"] == "syntax_rejected" || case["candidate_status"] == "unsupported" {
                assert!(result.is_err(), "{}", case["id"]);
            } else {
                assert_eq!(
                    serde_json::to_value(result.unwrap()).unwrap(),
                    case["records"],
                    "{}",
                    case["id"]
                );
            }
        }
    }

    #[test]
    fn refuses_the_whole_file_after_a_valid_prefix() {
        assert!(project("use a::B; fn broken( {}").is_err());
        assert!(project("use a::B; use {::a::C};").is_err());
    }

    #[test]
    fn preserves_bom_shebang_and_raw_spelling_without_expanding_macros() {
        let source = "\u{feff}#!/usr/bin/env rust-script\r\nmacro_rules! m { () => {use fake::X;} }\r\nuse café::r#type as _;\r\n";
        let leaves = project(source).unwrap();
        assert_eq!(leaves.len(), 1);
        assert_eq!(leaves[0].name.text, "r#type");
        assert_eq!(&source[leaves[0].name.span[0]..leaves[0].name.span[1]], "r#type");
        assert_eq!(leaves[0].alias.as_ref().unwrap().text, "_");
        assert_eq!(leaves[0].path[0].text, "café");
    }
}
