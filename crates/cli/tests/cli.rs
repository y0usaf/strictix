use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use strictix_core::json::JsonValue;

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_strictix"))
        .args(args)
        .output()
        .expect("binary starts")
}

fn run_in(cwd: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_strictix"))
        .current_dir(cwd)
        .args(args)
        .output()
        .expect("binary starts")
}

fn fixture(rel: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(rel)
}

fn rules_available() -> bool {
    let out = run(&["list"]);
    out.status.code() == Some(0)
        && String::from_utf8_lossy(&out.stdout).contains("unused-let-binding")
}

#[test]
fn help_exits_zero_and_mentions_commands() {
    let out = run(&["--help"]);
    assert_eq!(out.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("check"), "help mentions check");
    assert!(stdout.contains("fix"), "help mentions fix");
}

#[test]
fn version_prints_crate_version() {
    let out = run(&["--version"]);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(
        String::from_utf8_lossy(&out.stdout).trim(),
        "strictix 0.1.0"
    );
}

#[test]
fn list_exits_zero_and_prints_rules() {
    let out = run(&["list"]);
    assert_eq!(out.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(!stdout.is_empty(), "list output is non-empty");
    if stdout.lines().any(|l| l.contains("unused-let-binding")) {
        let line = stdout
            .lines()
            .find(|l| l.contains("unused-let-binding"))
            .expect("line exists");
        assert!(
            line.contains("warning"),
            "rule line carries a severity: {line}"
        );
    }
}

#[test]
fn check_clean_fixture_is_clean() {
    let out = run(&["check", fixture("clean.nix").to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("0 diagnostics"),
        "summary says clean: {stdout}"
    );
}

#[test]
fn check_clean_fixture_json_summary() {
    let out = run(&[
        "check",
        "--format",
        "json",
        fixture("clean.nix").to_str().unwrap(),
    ]);
    assert_eq!(out.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&out.stdout);
    let value = JsonValue::parse(&stdout).expect("output is valid JSON");
    assert_eq!(
        value
            .get("summary")
            .and_then(|s| s.get("diagnostics"))
            .and_then(JsonValue::as_number),
        Some(0.0),
        "json summary reports zero diagnostics"
    );
}

#[test]
fn check_dirty_fixture_fails_when_rules_exist() {
    let out = run(&["check", fixture("dirty.nix").to_str().unwrap()]);
    let code = out.status.code();
    if !rules_available() {
        assert_eq!(code, Some(0), "empty registry: exit 0 only");
        return;
    }
    assert_eq!(code, Some(1), "diagnostics found -> exit 1");
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("unused-let-binding"),
        "output names the fired rule: {stdout}"
    );
}

#[test]
fn disable_rule_cleans_dirty_fixture() {
    if !rules_available() {
        return;
    }
    let out = run(&[
        "check",
        "--disable",
        "unused-let-binding",
        fixture("dirty.nix").to_str().unwrap(),
    ]);
    assert_eq!(out.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("0 diagnostics"), "rule disabled: {stdout}");
}

#[test]
fn fix_rewrites_dirty_copy() {
    if !rules_available() {
        return;
    }
    let dir = std::env::temp_dir().join(format!(
        "strictix-cli-fix-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock")
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).expect("temp dir");
    let copy = dir.join("dirty-copy.nix");
    std::fs::copy(fixture("dirty.nix"), &copy).expect("copy fixture");

    let before = std::fs::read_to_string(&copy).expect("read before");
    let out = run(&["fix", copy.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(0));
    let after = std::fs::read_to_string(&copy).expect("read after");

    assert_ne!(before, after, "fix changed the file");
    assert_eq!(after, "2", "body survives: {after}");
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains(copy.to_str().unwrap()) || stdout.contains("fix"),
        "output mentions the file or a fix count: {stdout}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn fix_dry_run_does_not_write_and_shows_diff() {
    if !rules_available() {
        return;
    }
    let dir = std::env::temp_dir().join(format!(
        "strictix-cli-dry-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock")
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).expect("temp dir");
    let copy = dir.join("dirty-copy.nix");
    std::fs::copy(fixture("dirty.nix"), &copy).expect("copy fixture");

    let before = std::fs::read_to_string(&copy).expect("read before");
    let out = run(&["fix", "--dry-run", copy.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(0));
    let after = std::fs::read_to_string(&copy).expect("read after");
    assert_eq!(before, after, "dry-run leaves the file untouched");

    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("would apply 1 fix(es)"),
        "dry-run says would-apply: {stdout}"
    );
    assert!(
        stdout.contains("-let x = 1; in 2") && stdout.contains("+2"),
        "diff shown: {stdout}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn unknown_flag_is_an_error() {
    let out = run(&["check", "--definitely-not-a-flag"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("error:"),
        "stderr carries error: prefix"
    );
}

#[test]
fn unknown_command_is_an_error() {
    let out = run(&["frobnicate"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&out.stderr).contains("error:"));
}

#[test]
fn ignore_file_prunes_subdir() {
    let dir = fixture("ignore");
    let out = run_in(&dir, &["check", "."]);
    assert_eq!(out.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        !stdout.contains("dirty"),
        "ignored subdir is pruned: {stdout}"
    );
    assert!(
        stdout.contains("0 diagnostics"),
        "only the clean file: {stdout}"
    );
}

#[test]
fn walk_counts_nested_files() {
    let out = run(&["check", fixture("walk").to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("2 file(s) linted"),
        "both nested files linted: {stdout}"
    );
}

#[test]
fn missing_path_is_an_error() {
    let out = run(&["check", "/definitely/not/a/real/path.nix"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("error:"),
        "stderr carries error: prefix"
    );
}

#[test]
fn shallow_merge_requires_opt_in_and_disable_wins() {
    let dir = std::env::temp_dir().join(format!("strictix-opt-in-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("input.nix"), "{ a.x = 1; } // { a.y = 2; }").unwrap();
    let has_warning = |out: Output| {
        assert!(matches!(out.status.code(), Some(0 | 1)));
        String::from_utf8_lossy(&out.stdout).contains("shallow-merge-overwrite")
    };
    assert!(!has_warning(run_in(&dir, &["check", "input.nix"])));
    assert!(has_warning(run_in(
        &dir,
        &["check", "input.nix", "--enable", "shallow-merge-overwrite"]
    )));
    std::fs::write(
        dir.join("strictix.toml"),
        "[lint]\nenabled = [\"shallow-merge-overwrite\"]\n",
    )
    .unwrap();
    assert!(has_warning(run_in(&dir, &["check", "input.nix"])));
    assert!(!has_warning(run_in(
        &dir,
        &["check", "input.nix", "--disable", "shallow-merge-overwrite"]
    )));
    assert!(!has_warning(run_in(
        &dir,
        &[
            "check",
            "input.nix",
            "--enable",
            "shallow-merge-overwrite",
            "--disable",
            "shallow-merge-overwrite"
        ]
    )));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn scattered_documentation_reports_markdown_beside_the_document() {
    let dir = temp_tree(
        "docs",
        &[
            (
                "strictix.toml",
                "[lint]\nenabled = [\"scattered-documentation\"]\n\n[lint.\"scattered-documentation\"]\nfile = \"modules/README.md\"\n",
            ),
            ("modules/README.md", "# Layout\n"),
            ("modules/a/README.md", "# A\n"),
            ("modules/a/default.nix", "{ }\n"),
            ("modules/a/notes.txt", "text\n"),
        ],
    );
    let out = run_in(&dir, &["check"]);
    let text = stdout(&out);
    assert_eq!(out.status.code(), Some(1), "{text}");
    assert!(
        text.contains("./modules/a/README.md:1:1: warning[scattered-documentation]: documentation outside modules/README.md"),
        "{text}"
    );
    assert!(
        text.contains("1 file(s) linted, 1 diagnostic(s) found"),
        "{text}"
    );
    let off = run_in(&dir, &["check", "--disable", "scattered-documentation"]);
    assert_eq!(off.status.code(), Some(0), "{}", stdout(&off));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn unformatted_file_reports_the_first_line_the_formatter_changes() {
    let config = |command: &str| {
        format!("[lint]\nenabled = [\"unformatted-file\"]\n\n[lint.\"unformatted-file\"]\ncommand = \"{command}\"\n")
    };
    let dir = temp_tree(
        "unformatted",
        &[
            ("strictix.toml", &config("tr i I")),
            ("a.nix", "let\n  a = 1;\nin\n  a + 1\n"),
            ("b.nix", "{\n  i = ;\n}\n"),
        ],
    );
    let out = run_in(&dir, &["check"]);
    let text = stdout(&out);
    assert_eq!(out.status.code(), Some(1), "{text}");
    assert!(
        text.contains("./a.nix:3:1: warning[unformatted-file]: the formatter would change this file from this line on"),
        "{text}"
    );
    assert_eq!(
        text.matches("warning[unformatted-file]").count(),
        1,
        "{text}"
    );
    assert!(text.contains("./b.nix:2:"), "{text}");
    std::fs::write(dir.join("strictix.toml"), config("cat")).unwrap();
    std::fs::write(dir.join("b.nix"), "{ }\n").unwrap();
    let clean = run_in(&dir, &["check"]);
    assert_eq!(clean.status.code(), Some(0), "{}", stdout(&clean));
    std::fs::write(dir.join("strictix.toml"), config("false")).unwrap();
    let failed = run_in(&dir, &["check"]);
    assert_eq!(failed.status.code(), Some(1));
    assert!(
        String::from_utf8_lossy(&failed.stderr).contains("the formatter false failed"),
        "{}",
        String::from_utf8_lossy(&failed.stderr)
    );
    let off = run_in(&dir, &["check", "--disable", "unformatted-file"]);
    assert_eq!(off.status.code(), Some(0), "{}", stdout(&off));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn deprecated_package_alias_respects_local_literals_parens_and_nixpkgs_legacy_packages() {
    let dir = temp_tree(
        "deprecated-package-alias",
        &[
            ("local_let.nix", "let pkgs = { swww = 1; }; in pkgs.swww
"),
            ("local_rec.nix", "rec { pkgs = { swww = 1; }; x = pkgs.swww; }
"),
            ("paren_with.nix", "{ pkgs }: with (pkgs).xorg; libX11
"),
            (
                "nixpkgs_legacy.nix",
                "{ nixpkgs, system }: nixpkgs.legacyPackages.${system}.swww
",
            ),
            (
                "inputs_nixpkgs_legacy.nix",
                "{ inputs, system }: inputs.nixpkgs.legacyPackages.${system}.xorg.libX11
",
            ),
            (
                "with_nixpkgs_legacy_interp.nix",
                "{ nixpkgs, system }: with nixpkgs.legacyPackages.${system}.xorg; libX11
",
            ),
            (
                "with_nixpkgs_legacy_static.nix",
                "{ nixpkgs }: with nixpkgs.legacyPackages.x86_64-linux.xorg; libX11
",
            ),
            (
                "other_legacy_one.nix",
                "{ other, system }: other.legacyPackages.${system}.swww
",
            ),
            (
                "other_legacy_multi.nix",
                "{ other, system }: other.legacyPackages.${system}.xorg.libX11
",
            ),
        ],
    );

    let check = run_in(&dir, &["check", "."]);
    let check_out = stdout(&check);
    assert!(
        !check_out.contains("local_let.nix"),
        "local let pkgs should not trigger deprecated-package-alias: {check_out}"
    );
    assert!(
        !check_out.contains("local_rec.nix"),
        "local rec pkgs should not trigger deprecated-package-alias: {check_out}"
    );
    let paren_check = run_in(&dir, &["check", "paren_with.nix"]);
    assert!(
        !stdout(&paren_check).contains("deprecated-package-alias"),
        "parenthesized select base must not trigger deprecated-package-alias: {}",
        stdout(&paren_check)
    );
    let interp_check = run_in(
        &dir,
        &[
            "check",
            "--disable",
            "unsafe-with-shadowing",
            "with_nixpkgs_legacy_interp.nix",
        ],
    );
    assert!(
        stdout(&interp_check).contains("deprecated-package-alias"),
        "interpolated nixpkgs.legacyPackages with-scope should still report diagnostic: {}",
        stdout(&interp_check)
    );
    assert!(
        !check_out.contains("other_legacy_one.nix"),
        "other.legacyPackages single-segment alias should not trigger: {check_out}"
    );
    assert!(
        check_out.contains("other_legacy_multi.nix")
            && check_out.contains("deprecated-package-alias"),
        "other.legacyPackages multi-segment alias should report warning: {check_out}"
    );
    let other_multi_check = run_in(&dir, &["check", "other_legacy_multi.nix"]);
    let other_multi_out = stdout(&other_multi_check);
    assert!(
        !other_multi_out.contains("`sets` setting"),
        "multi-segment unknown receiver must not suggest sets setting: {other_multi_out}"
    );

    let fix = run_in(
        &dir,
        &[
            "fix",
            "--disable",
            "useless-parens",
            "--disable",
            "unsafe-with-shadowing",
            "--disable",
            "redundant-with",
            ".",
        ],
    );
    assert!(
        fix.status.code().is_some(),
        "fix exited cleanly: {}",
        stdout(&fix)
    );

    assert_eq!(
        std::fs::read_to_string(dir.join("local_let.nix")).unwrap(),
        "let pkgs = { swww = 1; }; in pkgs.swww
"
    );
    assert_eq!(
        std::fs::read_to_string(dir.join("local_rec.nix")).unwrap(),
        "rec { pkgs = { swww = 1; }; x = pkgs.swww; }
"
    );
    assert_eq!(
        std::fs::read_to_string(dir.join("paren_with.nix")).unwrap(),
        "{ pkgs }: with (pkgs).xorg; libX11
"
    );
    assert_eq!(
        std::fs::read_to_string(dir.join("nixpkgs_legacy.nix")).unwrap(),
        "{ nixpkgs, system }: nixpkgs.legacyPackages.${system}.awww
"
    );
    assert_eq!(
        std::fs::read_to_string(dir.join("inputs_nixpkgs_legacy.nix")).unwrap(),
        "{ inputs, system }: inputs.nixpkgs.legacyPackages.${system}.libx11
"
    );
    assert_eq!(
        std::fs::read_to_string(dir.join("with_nixpkgs_legacy_interp.nix")).unwrap(),
        "{ nixpkgs, system }: with nixpkgs.legacyPackages.${system}.xorg; libX11
"
    );
    assert_eq!(
        std::fs::read_to_string(dir.join("with_nixpkgs_legacy_static.nix")).unwrap(),
        "{ nixpkgs }: with nixpkgs.legacyPackages.x86_64-linux.xorg; nixpkgs.legacyPackages.x86_64-linux.libx11
"
    );
    assert_eq!(
        std::fs::read_to_string(dir.join("other_legacy_one.nix")).unwrap(),
        "{ other, system }: other.legacyPackages.${system}.swww
"
    );
    assert_eq!(
        std::fs::read_to_string(dir.join("other_legacy_multi.nix")).unwrap(),
        "{ other, system }: other.legacyPackages.${system}.xorg.libX11
"
    );

    std::fs::remove_dir_all(dir).unwrap();
}

fn temp_tree(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "strictix-{name}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock")
            .as_nanos()
    ));
    for (rel, text) in files {
        let path = dir.join(rel);
        std::fs::create_dir_all(path.parent().expect("parent")).expect("dir");
        std::fs::write(path, text).expect("write");
    }
    dir
}

fn stdout(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned()
}

#[test]
fn fix_json_reports_write_error_and_exits_nonzero() {
    use std::os::unix::fs::PermissionsExt as _;

    let dir = temp_tree("fix-json-write-err", &[("a.nix", "let unused = 1; in 2\n")]);
    let file = dir.join("a.nix");
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o444)).unwrap();
    if std::fs::OpenOptions::new().write(true).open(&file).is_ok() {
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644)).unwrap();
        std::fs::remove_dir_all(dir).unwrap();
        return;
    }
    let out = run_in(&dir, &["fix", "--format", "json", "a.nix"]);
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644)).unwrap();
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(
        out.status.code(),
        Some(1),
        "stdout={} stderr={stderr}",
        stdout(&out)
    );
    assert!(stderr.contains("error: a.nix:"), "{stderr}");
    assert!(
        stdout(&out).trim_start().starts_with('{'),
        "{}",
        stdout(&out)
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn unformatted_file_in_fix_mode_handles_utf8_and_preserves_diags_on_formatter_error() {
    let dir = temp_tree(
        "unformatted-fix-utf8",
        &[
            (
                "strictix.toml",
                "[lint]\nenabled = [\"unformatted-file\"]\n\n[lint.\"unformatted-file\"]\ncommand = \"tr x X\"\n",
            ),
            ("a.nix", "let\n  unused = 1;\n  msg = \"ééééé\";\nin\n  { x = msg; }\n"),
        ],
    );
    let out = run_in(&dir, &["fix", "--dry-run", "a.nix"]);
    let text = stdout(&out);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{text}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(text.contains("warning[unformatted-file]"), "{text}");

    std::fs::write(
        dir.join("strictix.toml"),
        "[lint]\nenabled = [\"unformatted-file\"]\n\n[lint.\"unformatted-file\"]\ncommand = \"false\"\n",
    )
    .unwrap();
    let failed = run_in(&dir, &["check", "a.nix"]);
    let text = stdout(&failed);
    let stderr = String::from_utf8_lossy(&failed.stderr);
    assert_eq!(failed.status.code(), Some(1));
    assert!(stderr.contains("the formatter false failed"), "{stderr}");
    assert!(text.contains("warning[unused-let-binding]"), "{text}");
    std::fs::remove_dir_all(dir).unwrap();
}

fn fix_text(name: &str, text: &str) -> (String, String) {
    let dir = temp_tree(name, &[("t.nix", text)]);
    let out = run_in(&dir, &["fix", "t.nix"]);
    let report = format!("{}{}", stdout(&out), String::from_utf8_lossy(&out.stderr));
    let fixed = std::fs::read_to_string(dir.join("t.nix")).expect("read");
    std::fs::remove_dir_all(dir).unwrap();
    (fixed, report)
}

#[test]
fn fix_leaves_an_unused_formal_of_a_closed_pattern_named_as_callers_pass_it() {
    let text = "({ a }: true) { a = 0; }\n";
    let (fixed, report) = fix_text("unused-formal", text);
    assert!(report.contains("unused-formal"), "{report}");
    assert_eq!(fixed, text, "{report}");
}

#[test]
fn fix_writes_lib_only_where_lib_is_bound_lexically() {
    let text = "let c = true; in with { a = 1; }; if c then [ 0 ] else [ ]\n";
    let (fixed, report) = fix_text("with-lib", text);
    assert!(!fixed.contains("lib."), "{fixed}\n{report}");
    let (fixed, report) = fix_text("let-lib", "{ lib }: c: if c then [ 0 ] else [ ]\n");
    assert_eq!(fixed, "{ lib }: c: lib.optional c 0\n", "{report}");
}

#[test]
fn check_parses_let_with_and_assert_as_formal_defaults() {
    let dir = temp_tree(
        "formal-defaults",
        &[(
            "t.nix",
            "{ a ? let b = 1; in b, c ? with { }; 1, d ? assert true; 1 }: a + c + d\n",
        )],
    );
    let out = run_in(&dir, &["check", "t.nix"]);
    let report = stdout(&out);
    assert!(!report.contains("syntax-error"), "{report}");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_quoted_name_in_rec_or_let_binds_what_refers_to_it() {
    let text = "rec { \"a\" = 0; b = a; }\n";
    let (fixed, report) = fix_text("quoted-rec", text);
    assert_eq!(fixed, text, "{report}");
    assert!(!report.contains("undefined-variable"), "{report}");
    let (_, report) = fix_text("quoted-let", "let \"a\" = 0; in a\n");
    assert!(!report.contains("undefined-variable"), "{report}");
}

#[test]
fn fix_defers_an_edit_that_partly_overlaps_another_instead_of_dropping_every_fix() {
    let (fixed, report) = fix_text("partial-overlap", "let a = 1; in let in a\n");
    assert!(!report.contains("Overlap"), "{report}");
    assert_eq!(fixed, "1\n", "{report}");
}
