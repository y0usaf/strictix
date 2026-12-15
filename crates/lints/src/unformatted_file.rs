use strictix_core::diagnostic::Severity;
use strictix_core::rules::Rule;


lint_rule! {
    pub struct UnformattedFile;
    code = "unformatted-file";
    name = "Unformatted file";
    description = "Flags a .nix file the project's formatter would change, at the first line it changes. `command` in `[lint.unformatted-file]` is the formatter's command line (split on spaces), which reads Nix on stdin and prints it formatted, such as `alejandra --quiet -`; the CLI runs it on every linted file, after fixes, and skips files with syntax errors. Opt-in, and inert without `command`; no automatic fix.";
    severity = Severity::Warning;
    default_enabled = false;
}
