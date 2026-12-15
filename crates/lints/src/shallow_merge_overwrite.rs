use std::collections::{BTreeMap, BTreeSet};

use strictix_core::{
    diagnostic::{Diagnostic, Severity},
    rules::Rule,
};
use strictix_syntax::{
    AstNode, AttrItem, AttrsetExpr, BinExpr, Expr, SyntaxKind, SyntaxNode,
};

use crate::lib_helpers::static_path;
use crate::schema::unwrap_parens;

pub struct ShallowMergeOverwrite;

impl Rule for ShallowMergeOverwrite {
    fn code(&self) -> &'static str {
        "shallow-merge-overwrite"
    }

    fn name(&self) -> &'static str {
        "Shallow merge overwrite"
    }

    fn description(&self) -> &'static str {
        "Flags literal attrset merges where the right-hand side replaces an attrset and loses known nested attributes from the left-hand side."
    }

    fn severity(&self) -> Severity {
        Severity::Warning
    }

    fn default_enabled(&self) -> bool {
        false
    }

    fn node_kind(&self) -> Option<SyntaxKind> {
        Some(SyntaxKind::BinExpr)
    }

    fn check_node(&self, node: &SyntaxNode, source: &str, diags: &mut Vec<Diagnostic>) {
        let Some(bin) = BinExpr::cast(node) else {
            return;
        };
        if bin.op() != Some(SyntaxKind::SlashSlash) {
            return;
        }
        let (Some(lhs), Some(rhs)) = (bin.lhs(), bin.rhs()) else {
            return;
        };
        let (Some(left), Some(right)) = (literal_shape(lhs, source), literal_shape(rhs, source))
        else {
            return;
        };

        let lost = left.iter().any(|(root, left_keys)| {
            left_keys.as_ref().is_some_and(|left_keys| {
                right
                    .get(root)
                    .and_then(Option::as_ref)
                    .is_some_and(|right_keys| left_keys.iter().any(|key| !right_keys.contains(key)))
            })
        });
        if lost {
            diags.push(Diagnostic::new(
                self.code(),
                self.severity(),
                "shallow merge overwrites nested attributes from the left-hand side",
                node.content_range(),
            ));
        }
    }
}

type Shape = BTreeMap<String, Option<BTreeSet<String>>>;

fn literal_shape(expr: Expr<'_>, source: &str) -> Option<Shape> {
    let Expr::Attrset(set) = unwrap_parens(expr) else {
        return None;
    };
    let mut shape = Shape::new();
    for item in set.items() {
        let AttrItem::Binding(binding) = item else {
            return None;
        };
        let path = static_path(Some(binding.attrpath()?), source)?;
        let first = path.first()?.clone();
        let children = if let Some(child) = path.get(1) {
            Some(BTreeSet::from([child.clone()]))
        } else {
            match unwrap_parens(binding.value()?) {
                Expr::Attrset(nested) => immediate_keys(nested, source),
                _ => None,
            }
        };
        shape
            .entry(first)
            .and_modify(|previous| match (previous.as_mut(), children.as_ref()) {
                (Some(previous), Some(children)) => previous.extend(children.iter().cloned()),
                _ => *previous = None,
            })
            .or_insert(children);
    }
    Some(shape)
}

fn immediate_keys(set: AttrsetExpr<'_>, source: &str) -> Option<BTreeSet<String>> {
    let mut keys = BTreeSet::new();
    for item in set.items() {
        let AttrItem::Binding(binding) = item else {
            return None;
        };
        let path = static_path(Some(binding.attrpath()?), source)?;
        keys.insert(path.first()?.clone());
    }
    Some(keys)
}
