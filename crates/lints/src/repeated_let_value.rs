use strictix_core::config::LintConfig;
use strictix_core::diagnostic::{Diagnostic, Severity};
use strictix_core::project::ProjectContext;
use strictix_core::rules::Rule;
use strictix_core::semantic::SemanticModel;
use strictix_syntax::{
    ApplyExpr, AstNode, AttrItem, AttrName, Expr, LetExpr, StringPart, SyntaxKind, SyntaxNode,
    TextRange,
};

use crate::repeated::{current_index, repeated};

const CODE: &str = "repeated-let-value";

fn computed(value: Expr<'_>, source: &str) -> bool {
    match value {
        Expr::Ident(_)
        | Expr::Int(_)
        | Expr::Float(_)
        | Expr::Path(_)
        | Expr::SearchPath(_)
        | Expr::Uri(_)
        | Expr::Select(_) => false,
        Expr::String(string) => string.parts().any(|p| matches!(p, StringPart::Interp(_))),
        Expr::IndString(string) => string.parts().any(|p| matches!(p, StringPart::Interp(_))),
        Expr::Paren(paren) => paren.expr().is_some_and(|e| computed(e, source)),
        Expr::Apply(apply) => !imports(apply, source),
        _ => true,
    }
}

fn imports(apply: ApplyExpr<'_>, source: &str) -> bool {
    let mut call = apply;
    loop {
        match call.func() {
            Some(Expr::Apply(inner)) => call = inner,
            Some(Expr::Paren(paren)) => match paren.expr() {
                Some(Expr::Apply(inner)) => call = inner,
                _ => return false,
            },
            Some(func @ Expr::Ident(_)) => {
                return func.content_text(source) == "import"
                    && matches!(call.arg(), Some(Expr::Path(_)));
            }
            _ => return false,
        }
    }
}

fn let_values(source: &str, root: &SyntaxNode) -> Vec<(String, TextRange, String)> {
    let mut found = Vec::new();
    for node in root.descendants() {
        if node.kind() != SyntaxKind::LetExpr {
            continue;
        }
        let Some(bindings) = LetExpr::cast(node).and_then(|l| l.bindings()) else {
            continue;
        };
        for item in bindings.items() {
            let AttrItem::Binding(binding) = item else {
                continue;
            };
            let Some(path) = binding.attrpath() else {
                continue;
            };
            let mut elements = path.elements();
            let (Some(AttrName::Ident(name)), None) = (elements.next(), elements.next()) else {
                continue;
            };
            let Some(value) = binding.value() else {
                continue;
            };
            if computed(value, source) {
                found.push((
                    normalized(value.content_text(source)),
                    binding.syntax().content_range(),
                    name.text(source).to_owned(),
                ));
            }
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
        let_values,
        |value, site, count, others| {
            let shown_value = if value.chars().count() > 60 {
                format!("{}...", value.chars().take(57).collect::<String>())
            } else {
                value.to_owned()
            };
            format!(
                "`{} = {shown_value}` is computed here and in {count} other modules ({others}); define it once, as an option or an argument the modules read",
                site.name
            )
        },
    ))
}

use crate::lib_helpers::normalized;

lint_rule! {
    pub struct RepeatedLetValue;
    code = CODE;
    name = "Repeated let value";
    description = "Flags a value that `let` bindings compute in at least `min-modules` (default 4) files, compared by whitespace-normalized text whatever the binding's name: `runtimeDir = \"/run/user/${toString user.uid}\";` in four modules is one fact computed four times. Aliases (a name or attribute path such as `config.user.name`), literals, plain strings and `import ./x.nix` applied to any arguments (the file is the one definition each module reads) are not computations and are skipped. Every site is reported, naming the others; define the value once, as a read-only option or a module argument. Files under a `lint.generated` prefix are left out.";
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
