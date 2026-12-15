use std::collections::HashSet;

use strictix_core::semantic::{BindingKind, SemanticModel};
use strictix_syntax::{
    AstNode, AttrName, Attrpath, AttrsetExpr, Expr, InheritStmt, LambdaExpr, NodeOrToken,
    StringExpr, StringPart, SyntaxKind, SyntaxNode, SyntaxToken, TextRange, WithExpr,
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum LibraryValue {
    Library,
    Function(&'static str),
}

fn member(base: LibraryValue, name: &str) -> Option<LibraryValue> {
    if base != LibraryValue::Library {
        return None;
    }
    [
        "mkIf",
        "mkDefault",
        "mkForce",
        "mkOptionDefault",
        "mkOverride",
        "mkMerge",
        "optional",
        "optionals",
        "optionalAttrs",
        "optionalString",
    ]
    .into_iter()
    .find(|candidate| *candidate == name)
    .map(LibraryValue::Function)
}

pub(crate) fn library_member(model: &SemanticModel<'_>, expr: Expr<'_>) -> Option<&'static str> {
    match library_value(model, expr, 32)? {
        LibraryValue::Function(name) => Some(name),
        LibraryValue::Library => None,
    }
}

pub(crate) fn unparen(mut expr: Expr<'_>) -> Option<Expr<'_>> {
    while let Expr::Paren(paren) = expr {
        expr = paren.expr()?;
    }
    Some(expr)
}

pub(crate) fn unwrap_parens(expr: Expr<'_>) -> Expr<'_> {
    let mut current = expr;
    while let Expr::Paren(paren) = current {
        match paren.expr() {
            Some(inner) => current = inner,
            None => break,
        }
    }
    current
}

pub(crate) fn decode_escapes(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some('t') => out.push('\t'),
            Some('\\') => out.push('\\'),
            Some('"') => out.push('"'),
            Some('\'') => out.push('\''),
            Some('$') => out.push('$'),
            Some(other) => {
                out.push('\\');
                out.push(other);
            }
            None => out.push('\\'),
        }
    }
    out
}

pub(crate) fn decode_string(string: StringExpr<'_>, source: &str) -> String {
    let mut out = String::new();
    for part in string.parts() {
        if let StringPart::Content(token) = part {
            out.push_str(&decode_escapes(token.text(source)));
        }
    }
    out
}

pub(crate) fn static_path(path: Option<Attrpath<'_>>, source: &str) -> Option<Vec<String>> {
    path?
        .elements()
        .map(|element| match element {
            AttrName::Ident(token) => Some(token.text(source).to_string()),
            AttrName::Str(string)
                if !string.parts().any(|p| matches!(p, StringPart::Interp(_))) =>
            {
                let range = string.syntax().content_range();
                let text = &source[range.start() as usize..range.end() as usize];
                if text.contains('\\') {
                    return None;
                }
                Some(text.strip_prefix('"')?.strip_suffix('"')?.to_string())
            }
            AttrName::Str(_) | AttrName::Interp(_) => None,
        })
        .collect()
}

pub(crate) fn bool_literal(expr: Expr<'_>, source: &str) -> Option<bool> {
    match unwrap_parens(expr) {
        Expr::Ident(token) if token.text(source) == "true" => Some(true),
        Expr::Ident(token) if token.text(source) == "false" => Some(false),
        _ => None,
    }
}

pub(crate) fn is_definitely_boolean(expr: Expr<'_>, source: &str) -> bool {
    match unwrap_parens(expr) {
        Expr::Unary(_) | Expr::HasAttr(_) => true,
        Expr::Bin(binary) => matches!(
            binary.op(),
            Some(
                SyntaxKind::EqEq
                    | SyntaxKind::Neq
                    | SyntaxKind::Lt
                    | SyntaxKind::LtEq
                    | SyntaxKind::Gt
                    | SyntaxKind::GtEq
                    | SyntaxKind::AndAnd
                    | SyntaxKind::OrOr
                    | SyntaxKind::Arrow
            )
        ),
        other => bool_literal(other, source).is_some(),
    }
}

pub(crate) fn atom_text<'a>(expr: Expr<'a>, source: &'a str) -> Option<&'a str> {
    match expr {
        Expr::Ident(t) | Expr::Int(t) => Some(t.text(source)),
        _ => None,
    }
}

pub(crate) fn has_comment(node: &SyntaxNode) -> bool {
    node.children().iter().any(|child| match child {
        NodeOrToken::Token(token) => token.kind() == SyntaxKind::Comment,
        NodeOrToken::Node(inner) => has_comment(inner),
    })
}

pub(crate) fn text(source: &str, range: TextRange) -> &str {
    &source[range.start() as usize..range.end() as usize]
}

pub(crate) fn walk<'a>(
    node: &'a SyntaxNode,
    ancestors: &mut Vec<&'a SyntaxNode>,
    f: &mut impl FnMut(&'a SyntaxNode, &[&'a SyntaxNode]),
) {
    f(node, ancestors);
    ancestors.push(node);
    for child in node.child_nodes() {
        walk(child, ancestors, f);
    }
    ancestors.pop();
}

pub(crate) fn walk_tokens<'a>(node: &'a SyntaxNode, f: &mut impl FnMut(&'a SyntaxToken)) {
    for child in node.children() {
        match child {
            NodeOrToken::Token(t) => f(t),
            NodeOrToken::Node(n) => walk_tokens(n, f),
        }
    }
}

pub(crate) fn attrset_of(value: Expr<'_>) -> Option<AttrsetExpr<'_>> {
    match value {
        Expr::Paren(paren) => paren.expr().and_then(attrset_of),
        Expr::Attrset(set) => Some(set),
        Expr::RecAttrset(set) => set.attrset(),
        _ => None,
    }
}

pub(crate) fn normalized(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub(crate) const RESERVED_HEADS: [&str; 5] =
    ["imports", "options", "_module", "disabledModules", "key"];

pub(crate) fn module_body(expr: Expr<'_>) -> Option<Expr<'_>> {
    let mut expr = expr;
    loop {
        match unwrap_parens(expr) {
            Expr::Lambda(lambda) => expr = lambda.body()?,
            Expr::Let(let_expr) => expr = let_expr.body()?,
            Expr::With(with) => expr = with.body()?,
            Expr::Attrset(_) | Expr::RecAttrset(_) => return Some(expr),
            _ => return None,
        }
    }
}

pub(crate) fn resolve_lambda<'a>(
    expr: Option<Expr<'a>>,
    model: &SemanticModel<'a>,
    seen: &mut HashSet<u32>,
) -> Option<LambdaExpr<'a>> {
    match expr? {
        Expr::Lambda(l) => Some(l),
        Expr::Paren(p) => resolve_lambda(p.expr(), model, seen),
        Expr::Ident(token) => {
            if !seen.insert(token.range().start()) {
                return None;
            }
            resolve_lambda(
                Some(crate::static_binding::value(token, model)?),
                model,
                seen,
            )
        }
        _ => None,
    }
}

fn library_value(model: &SemanticModel<'_>, expr: Expr<'_>, fuel: usize) -> Option<LibraryValue> {
    let fuel = fuel.checked_sub(1)?;
    match unparen(expr)? {
        Expr::Select(select) if select.default().is_none() => {
            let base = library_value(model, select.base()?, fuel)?;
            let mut path = select.attrpath()?.elements();
            let AttrName::Ident(name) = path.next()? else {
                return None;
            };
            if path.next().is_some() {
                return None;
            }
            member(base, name.text(model.source()))
        }
        Expr::Ident(token) => {
            let name = token.text(model.source());
            if let Some(binding) = model.resolve(token) {
                if !crate::static_binding::resolves_to(token, binding.name, model) {
                    return None;
                }
                if binding.kind == BindingKind::LambdaParam && name == "lib" {
                    return Some(LibraryValue::Library);
                }
                if let Some(value) = crate::static_binding::value(token, model) {
                    return library_value(model, value, fuel);
                }
                let mut inherit = None;
                model
                    .root()
                    .walk_containing(binding.name.range().start(), |node| {
                        if let Some(stmt) = InheritStmt::cast(node)
                            .filter(|i| i.names().any(|n| n.range() == binding.name.range()))
                        {
                            inherit = Some(stmt);
                            true
                        } else {
                            false
                        }
                    });
                let inherit = inherit?;
                return member(library_value(model, inherit.source()?, fuel)?, name);
            }
            let reference = model.reference_at(token.range())?;
            if let Some(site) = reference.via_with {
                let range = model.with_sites()[site].scope_range;
                let mut with_expr = None;
                model.root().walk_containing(range.start(), |node| {
                    if let Some(expr) = WithExpr::cast(node).filter(|expr| expr.range() == range) {
                        with_expr = Some(expr);
                        true
                    } else {
                        false
                    }
                });
                let scope = with_expr?.scope()?;
                return member(library_value(model, scope, fuel)?, name);
            }
            (name == "lib" && crate::static_binding::is_unshadowed(token, model))
                .then_some(LibraryValue::Library)
        }
        _ => None,
    }
}
