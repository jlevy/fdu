//! Written non-associated type alias items; associated types and expansion are separate.

use std::collections::BTreeMap;

use proc_macro2::Span;
use serde::Serialize;
use syn::spanned::Spanned as _;
use syn::visit::{self, Visit};

use super::{Owner, Range, attached_comments};

#[derive(Serialize)]
pub(super) struct TypeAlias<'source> {
    kind: &'static str,
    name: &'source str,
    raw: bool,
    item: Range,
    name_span: Range,
    generics: Option<Range>,
    where_clause: Option<Range>,
    visibility: Option<Range>,
    rhs: Range,
    semicolon: Range,
    owner: Owner,
}

struct Aliases<'source> {
    source: &'source str,
    prefix: usize,
    owner: Owner,
    records: Vec<TypeAlias<'source>>,
    error: Option<String>,
    attached_comments: BTreeMap<usize, usize>,
}

impl<'source> Aliases<'source> {
    fn range(&self, span: Span) -> Result<Range, String> {
        let range = span.byte_range();
        let start = self.prefix.checked_add(range.start).ok_or("span overflow")?;
        let end = self.prefix.checked_add(range.end).ok_or("span overflow")?;
        self.source.get(start..end).ok_or("span outside original UTF-8")?;
        Ok([start, end])
    }

    fn item_range(&self, span: Span) -> Result<Range, String> {
        let mut range = self.range(span)?;
        if let Some(&start) = self.attached_comments.get(&range[0]) {
            range[0] = start;
        }
        Ok(range)
    }

    fn alias(&self, node: &syn::ItemType) -> Result<TypeAlias<'source>, String> {
        let item = self.item_range(node.span())?;
        let mut name_span = self.range(node.ident.span())?;
        let raw = self.source[name_span[0]..name_span[1]].starts_with("r#");
        if raw {
            name_span[0] += 2;
        }
        let generics = match (&node.generics.lt_token, &node.generics.gt_token) {
            (Some(left), Some(right)) => {
                Some([self.range(left.span())?[0], self.range(right.span())?[1]])
            }
            (None, None) => None,
            _ => return Err("incomplete alias generic parameter list".into()),
        };
        let where_clause = node
            .generics
            .where_clause
            .as_ref()
            .map(|clause| self.range(clause.span()))
            .transpose()?;
        let visibility = match node.vis {
            syn::Visibility::Inherited => None,
            _ => Some(self.range(node.vis.span())?),
        };
        let rhs = self.range(node.ty.span())?;
        let semicolon = self.range(node.semi_token.span())?;
        if !(self.owner.span[0] <= item[0]
            && item[0] <= name_span[0]
            && name_span[0] < name_span[1]
            && name_span[1] <= rhs[0]
            && rhs[0] < rhs[1]
            && rhs[1] <= semicolon[0]
            && semicolon[0] < semicolon[1]
            && semicolon[1] == item[1]
            && item[1] <= self.owner.span[1])
        {
            return Err("alias ranges are not ordered within their owner".into());
        }
        Ok(TypeAlias {
            kind: "type_alias",
            name: &self.source[name_span[0]..name_span[1]],
            raw,
            item,
            name_span,
            generics,
            where_clause,
            visibility,
            rhs,
            semicolon,
            owner: self.owner.clone(),
        })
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

// These are the same whole-source Verbatim admission boundaries as the function
// projection. A supported prefix never substitutes for a complete source.
macro_rules! reject_verbatim {
    ($method:ident, $kind:ident, $message:literal) => {
        fn $method(&mut self, node: &'ast syn::$kind) {
            if matches!(node, syn::$kind::Verbatim(_)) {
                self.error = Some($message.into());
            } else {
                visit::$method(self, node);
            }
        }
    };
}

impl<'ast> Visit<'ast> for Aliases<'_> {
    fn visit_item_type(&mut self, node: &'ast syn::ItemType) {
        match self.alias(node) {
            Ok(record) => self.records.push(record),
            Err(error) => self.error = Some(error),
        }
        visit::visit_item_type(self, node);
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

    fn visit_item_fn(&mut self, node: &'ast syn::ItemFn) {
        self.scope("FN", node.span(), |this| visit::visit_item_fn(this, node));
    }

    fn visit_impl_item_fn(&mut self, node: &'ast syn::ImplItemFn) {
        self.scope("FN", node.span(), |this| visit::visit_impl_item_fn(this, node));
    }

    fn visit_trait_item_fn(&mut self, node: &'ast syn::TraitItemFn) {
        self.scope("FN", node.span(), |this| visit::visit_trait_item_fn(this, node));
    }

    fn visit_foreign_item_fn(&mut self, node: &'ast syn::ForeignItemFn) {
        self.scope("FN", node.span(), |this| visit::visit_foreign_item_fn(this, node));
    }

    reject_verbatim!(visit_item, Item, "unmodelled item syntax");
    reject_verbatim!(visit_impl_item, ImplItem, "unmodelled impl item syntax");
    reject_verbatim!(visit_trait_item, TraitItem, "unmodelled trait item syntax");
    reject_verbatim!(visit_foreign_item, ForeignItem, "unmodelled foreign item syntax");
    reject_verbatim!(visit_expr, Expr, "unmodelled expression syntax");
    reject_verbatim!(visit_type, Type, "unmodelled type syntax");
    reject_verbatim!(visit_pat, Pat, "unmodelled pattern syntax");
}

pub(super) fn project(source: &str) -> Result<Vec<TypeAlias<'_>>, String> {
    // The pinned rust-analyzer cannot admit this prefix. Keep its refusal in the
    // new opt-in profile without changing the existing function projection.
    if source.starts_with('\u{feff}') {
        return Err("the native alias profile does not admit a UTF-8 BOM".into());
    }
    let file = syn::parse_file(source).map_err(|error| error.to_string())?;
    let prefix = file.shebang.as_ref().map_or(0, String::len);
    let mut visitor = Aliases {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_independent_alias_labels_and_refuses_the_whole_source() {
        let fixture: serde_json::Value = serde_json::from_str(include_str!(
            "../../../../fixtures/rust-native/type-alias-records.expected.json"
        ))
        .unwrap();
        for case in fixture["cases"].as_array().unwrap() {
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
        assert!(project("type Earlier = u8;\nuse {::a::B};\n").is_err());
    }
}
