use std::collections::HashSet;
use strictix_core::config::LintConfig;
use strictix_core::diagnostic::{Diagnostic, Severity};
use strictix_core::project::ProjectContext;
use strictix_core::rules::Rule;
use strictix_core::semantic::SemanticModel;
use strictix_syntax::{
    AstNode, AttrItem, AttrName, AttrsetExpr, Expr, StringPart, SyntaxKind, SyntaxNode, TextRange,
};

use crate::lib_helpers::attrset_of;
use crate::repeated::{current_index, repeated};

const CODE: &str = "repeated-dynamic-path";

fn dynamic(name: AttrName<'_>, source: &str) -> Option<String> {
    let interp = match name {
        AttrName::Interp(interp) => interp,
        AttrName::Str(string) => {
            let mut parts = string.parts();
            let (Some(StringPart::Interp(interp)), None) = (parts.next(), parts.next()) else {
                return None;
            };
            interp
        }
        AttrName::Ident(_) => return None,
    };
    let Some(Expr::Select(select)) = interp.expr() else {
        return None;
    };
    Some(format!("${{{}}}", normalized(select.syntax().text(source))))
}

fn segment(name: AttrName<'_>, source: &str) -> String {
    match name {
        AttrName::Ident(token) => token.text(source).to_owned(),
        AttrName::Str(string) => string.syntax().text(source).to_owned(),
        AttrName::Interp(interp) => normalized(interp.syntax().text(source)),
    }
}

fn walk(
    set: AttrsetExpr<'_>,
    prefix: &[String],
    source: &str,
    nested: &mut HashSet<u32>,
    found: &mut Vec<(String, TextRange)>,
) {
    nested.insert(set.syntax().range().start());
    for item in set.items() {
        let AttrItem::Binding(binding) = item else {
            continue;
        };
        let Some(path) = binding.attrpath() else {
            continue;
        };
        let mut key = prefix.to_vec();
        let mut hit = None;
        for name in path.elements() {
            if let Some(text) = dynamic(name, source) {
                key.push(text);
                hit = Some(key.clone());
                break;
            }
            key.push(segment(name, source));
        }
        if let Some(hit) = hit {
            let hit = if hit.first().is_some_and(|s| s == "config") && hit.len() > 2 {
                &hit[1..]
            } else {
                &hit[..]
            };
            found.push((hit.join("."), path.syntax().content_range()));
            continue;
        }
        if let Some(inner) = binding.value().and_then(attrset_of) {
            walk(inner, &key, source, nested, found);
        }
    }
}

fn module_paths(root: &SyntaxNode, source: &str) -> Vec<(String, TextRange)> {
    let mut nested = HashSet::new();
    let mut found = Vec::new();
    for node in root.descendants() {
        if node.kind() != SyntaxKind::AttrsetExpr || nested.contains(&node.range().start()) {
            continue;
        }
        if let Some(set) = AttrsetExpr::cast(node) {
            walk(set, &[], source, &mut nested, &mut found);
        }
    }
    found
}

struct Findings(Vec<Vec<(TextRange, String)>>);

fn index(project: &ProjectContext, config: &LintConfig) -> Findings {
    Findings(repeated(
        project,
        config,
        CODE,
        |source, root| {
            module_paths(root, source)
                .into_iter()
                .map(|(path, range)| (path, range, String::new()))
                .collect()
        },
        |path, _site, count, others| {
            format!(
                "`{path}` is spelled out here and in {count} other modules ({others}); declare one option with a static path and pass its definitions on once with `{path} = lib.mkAliasDefinitions options.<that option>;`"
            )
        },
    ))
}

use crate::lib_helpers::normalized;

lint_rule! {
    pub struct RepeatedDynamicPath;
    code = CODE;
    name = "Repeated dynamic path";
    description = "Flags an option path with a computed segment, such as `manzil.users.${config.user.name}` or `finix.persistence.allowlist.users.${config.user.name}`, that at least `min-modules` (default 4) files spell out. The path runs up to and including the first segment that is a whole interpolated attribute path (`${a.b}`; a bare `${name}`, usually a lambda parameter, does not count), with a leading `config.` dropped, and each module is counted once. Every site is reported, naming the others: declare one option with a static path (a `deferredModule`, or `attrsOf deferredModule`, keeps each definition as written) and set the dynamic path once to `lib.mkAliasDefinitions options.<that option>`, which passes every definition on in module order, so the target sees the same definitions in the same order and each module writes a short static path. Files under a `lint.generated` prefix are left out.";
    severity = Severity::Warning;
    default_enabled = false;
    @
    fn check_file_project(
        &self,
        model: &SemanticModel,
        config: &LintConfig,
        project: Option<&ProjectContext>,
        diags: &mut Vec<Diagnostic>,
    ) {
        let Some(project) = project else {
            return;
        };
        let Some(current) = current_index(model, project) else {
            return;
        };
        let findings = project.memo(|project| index(project, config));
        for (range, message) in &findings.0[current] {
            diags.push(self.diag(&message, *range));
        }
    }
}
