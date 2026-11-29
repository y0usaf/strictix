use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_strictix-import"))
        .args(args)
        .output()
        .expect("binary starts")
}

fn run_in(cwd: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_strictix-import"))
        .current_dir(cwd)
        .args(args)
        .output()
        .expect("binary starts")
}

fn temp_tree(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "strictix-import-{name}-{}-{}",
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
fn help_and_version_work() {
    let help = run(&["--help"]);
    assert_eq!(help.status.code(), Some(0));
    let help_text = stdout(&help);
    assert!(help_text.contains("--generators"), "{help_text}");
    assert!(help_text.contains("--split"), "{help_text}");
    assert!(help_text.contains("--dry-run"), "{help_text}");

    let ver = run(&["--version"]);
    assert_eq!(ver.status.code(), Some(0));
    assert_eq!(stdout(&ver).trim(), "strictix-import 0.1.0");

    let bad = run(&["--no-such-flag"]);
    assert_ne!(bad.status.code(), Some(0));
}

#[test]
fn import_split_keeps_target_when_any_module_cannot_bind_generators() {
    let dir = temp_tree(
        "import-split-partial",
        &[
            ("x.lua", "return 1\n"),
            ("a.nix", "{ ... }: { src = ./x.lua; }\n"),
            ("b.nix", "pkgs: { src = ./x.lua; }\n"),
        ],
    );
    let out = run_in(&dir, &["--split", "."]);
    let text = stdout(&out);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{text}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        dir.join("x.lua").exists(),
        "shared file must not be deleted"
    );
    assert!(
        !dir.join("x.lua.nix").exists(),
        "split file must not be written"
    );
    assert_eq!(
        std::fs::read_to_string(dir.join("a.nix")).unwrap(),
        "{ ... }: { src = ./x.lua; }\n"
    );
    assert_eq!(
        std::fs::read_to_string(dir.join("b.nix")).unwrap(),
        "pkgs: { src = ./x.lua; }\n"
    );
    assert!(text.contains("kept "), "{text}");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn import_keeps_target_with_unrecognized_or_unparseable_references() {
    let dir = temp_tree(
        "import-unrecognized",
        &[
            ("init.lua", "return 1\n"),
            ("other.lua", "return 2\n"),
            (
                "a.nix",
                "{ generators, ... }: {\n  text = builtins.readFile ./init.lua;\n  extra = builtins.path { path = ./init.lua; };\n  ok = builtins.readFile ./other.lua;\n}\n",
            ),
            ("broken.nix", "{ x = ; y = ./other.lua;\n"),
        ],
    );
    let out = run_in(&dir, &["."]);
    let text = stdout(&out);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{text}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(dir.join("init.lua").exists(), "init.lua must be kept");
    assert!(dir.join("other.lua").exists(), "other.lua must be kept");
    assert!(
        text.contains("referenced outside supported import sites"),
        "{text}"
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn import_refuses_target_outside_scanned_root() {
    let dir = temp_tree(
        "import-outside-root",
        &[
            ("shared/init.lua", "return 1\n"),
            (
                "modules/a.nix",
                "{ generators, ... }: { text = builtins.readFile ../shared/init.lua; }\n",
            ),
        ],
    );
    let out = run_in(&dir, &["modules"]);
    let text = stdout(&out);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{text}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        dir.join("shared/init.lua").exists(),
        "outside file must not be deleted"
    );
    assert!(text.contains("outside the scanned root"), "{text}");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn import_split_refuses_to_overwrite_existing_split_file() {
    let dir = temp_tree(
        "import-split-exists",
        &[
            ("x.lua", "return 1\n"),
            ("x.lua.nix", "{ existing = true; }\n"),
            ("a.nix", "{ generators, ... }: { src = ./x.lua; }\n"),
        ],
    );
    let out = run_in(&dir, &["--split", "."]);
    let text = stdout(&out);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{text}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(dir.join("x.lua").exists());
    assert_eq!(
        std::fs::read_to_string(dir.join("x.lua.nix")).unwrap(),
        "{ existing = true; }\n"
    );
    assert!(text.contains("already exists"), "{text}");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn import_single_file_keeps_target_referenced_by_sibling_module() {
    let dir = temp_tree(
        "import-single-file",
        &[
            ("x.lua", "return 1\n"),
            (
                "a.nix",
                "{ generators, ... }: { text = builtins.readFile ./x.lua; }\n",
            ),
            ("b.nix", "{ other = ./x.lua; }\n"),
        ],
    );
    let out = run_in(&dir, &["a.nix"]);
    let text = stdout(&out);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{text}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(dir.join("x.lua").exists());
    assert!(
        text.contains("referenced outside supported import sites"),
        "{text}"
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[cfg(unix)]
#[test]
fn import_keeps_targets_under_interpolated_or_dynamic_directory_paths() {
    let cases = [
        (
            "interp-same-dir",
            "{ generators, ... }: { a = builtins.readFile ./a.lua; }\n",
            "map (n: builtins.readFile ./${n}.lua) [ \"a\" ]\n",
        ),
        (
            "interp-prefix",
            "{ generators, ... }: { a = builtins.readFile ./a.lua; }\n",
            "map (n: builtins.readFile ./a${n}.lua) [ \"\" ]\n",
        ),
        (
            "dir-concat",
            "{ generators, ... }: { a = builtins.readFile ./a.lua; }\n",
            "{ other = builtins.readFile (./. + \"/a.lua\"); }\n",
        ),
        (
            "dir-string-interp",
            "{ generators, ... }: { a = builtins.readFile ./a.lua; }\n",
            "{ other = builtins.readFile \"${./.}/a.lua\"; }\n",
        ),
        (
            "dir-readdir",
            "{ generators, ... }: { a = builtins.readFile ./a.lua; }\n",
            "{ entries = builtins.readDir ./.; }\n",
        ),
    ];
    for (name, mod_a, mod_b) in cases {
        let dir = temp_tree(
            name,
            &[("a.lua", "return 1\n"), ("a.nix", mod_a), ("b.nix", mod_b)],
        );
        let out = run_in(&dir, &["."]);
        let text = stdout(&out);
        assert_eq!(
            out.status.code(),
            Some(0),
            "{name}: {text}\n{}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(
            dir.join("a.lua").exists(),
            "{name}: a.lua must not be deleted"
        );
        assert!(
            text.contains("may be referenced dynamically"),
            "{name}: expected dynamic-ref keep reason, got:\n{text}"
        );
        std::fs::remove_dir_all(dir).unwrap();
    }

    let dir = temp_tree(
        "interp-prefix-existing-dir",
        &[
            ("sub/keep.txt", "x\n"),
            ("sub-extra/a.lua", "return 1\n"),
            (
                "a.nix",
                "{ generators, ... }: { a = builtins.readFile ./sub-extra/a.lua; }\n",
            ),
            (
                "b.nix",
                "map (n: builtins.readFile ./sub${n}/a.lua) [ \"-extra\" ]\n",
            ),
        ],
    );
    let out = run_in(&dir, &["."]);
    let text = stdout(&out);
    assert_eq!(
        out.status.code(),
        Some(0),
        "interp-prefix-existing-dir: {text}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        dir.join("sub-extra/a.lua").exists(),
        "sub-extra/a.lua must not be deleted when ./sub is an existing directory"
    );
    assert!(
        text.contains("may be referenced dynamically"),
        "expected dynamic-ref keep reason, got:\n{text}"
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn import_keeps_target_referenced_from_sibling_directory_outside_scanned_root() {
    let dir = temp_tree(
        "sibling-ref",
        &[
            ("flake.nix", "{ outputs = _: {}; }\n"),
            ("modules/x.lua", "return 1\n"),
            (
                "modules/a.nix",
                "{ generators, ... }: { text = builtins.readFile ./x.lua; }\n",
            ),
            (
                "hosts/b.nix",
                "{ text = builtins.readFile ../modules/x.lua; }\n",
            ),
        ],
    );
    let out = run_in(&dir, &["modules"]);
    let text = stdout(&out);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{text}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        dir.join("modules/x.lua").exists(),
        "x.lua must not be deleted when hosts/b.nix references it"
    );
    assert!(
        text.contains("kept") && text.contains("hosts/b.nix"),
        "expected kept reason mentioning hosts/b.nix, got:\n{text}"
    );

    let out_sub = run_in(&dir.join("modules"), &["."]);
    let text_sub = stdout(&out_sub);
    assert_eq!(
        out_sub.status.code(),
        Some(0),
        "{text_sub}\n{}",
        String::from_utf8_lossy(&out_sub.stderr)
    );
    assert!(
        dir.join("modules/x.lua").exists(),
        "x.lua must not be deleted when run from inside modules/"
    );
    assert!(
        text_sub.contains("kept") && text_sub.contains("hosts/b.nix"),
        "expected kept reason mentioning hosts/b.nix from subdir, got:\n{text_sub}"
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn import_keeps_targets_when_flake_copies_project_root() {
    let cases = [
        ("flake-src-dot", "{ outputs = _: { src = ./.; }; }\n"),
        (
            "flake-clean-source-dot",
            "{ outputs = { lib, ... }: { clean = lib.cleanSource ./.; }; }\n",
        ),
        (
            "flake-filter-source-dot",
            "{ outputs = _: { clean = builtins.filterSource (_: _: true) ./.; }; }\n",
        ),
        (
            "flake-fileset-dot",
            "{ outputs = { lib, ... }: { clean = lib.fileset.unions [ ./. ]; }; }\n",
        ),
        (
            "flake-sources-regex-dot",
            "{ outputs = { lib, ... }: { clean = lib.sources.sourceByRegex ./. [ \".*\" ]; }; }\n",
        ),
    ];
    for (name, flake) in cases {
        let dir = temp_tree(
            name,
            &[
                ("flake.nix", flake),
                ("modules/x.lua", "return 1\n"),
                (
                    "modules/a.nix",
                    "{ generators, ... }: { text = builtins.readFile ./x.lua; }\n",
                ),
            ],
        );
        let out = run_in(&dir, &["--dry-run", "modules"]);
        let text = stdout(&out);
        assert_eq!(
            out.status.code(),
            Some(0),
            "{name}: {text}\n{}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(
            dir.join("modules/x.lua").exists(),
            "{name}: modules/x.lua must be preserved"
        );
        assert!(
            text.contains("may be referenced dynamically"),
            "{name}: expected dynamic-dir keep reason, got:\n{text}"
        );
        std::fs::remove_dir_all(dir).unwrap();
    }
}

#[test]
fn import_allows_conversion_when_flake_has_non_copy_modules_dir() {
    let dir = temp_tree(
        "flake-modules-dir",
        &[
            (
                "flake.nix",
                "{ outputs = _: { modules = [ ./hosts/x ./modules ]; }; }\n",
            ),
            ("hosts/x/default.nix", "{}\n"),
            ("modules/default.nix", "{}\n"),
            ("modules/x.lua", "return 1\n"),
            (
                "modules/a.nix",
                "{ generators, ... }: { text = builtins.readFile ./x.lua; }\n",
            ),
            (
                "modules/b.nix",
                "{ generators, ... }: { text = builtins.readFile ./x.lua; }\n",
            ),
        ],
    );
    let out = run_in(&dir, &["--dry-run", "modules"]);
    let text = stdout(&out);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{text}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        !text.contains("may be referenced dynamically"),
        "non-copy modules = [ ./hosts/x ] must not block conversions:\n{text}"
    );
    assert!(
        text.contains("read by several modules"),
        "expected import to advance past dynamic-dir checks, got:\n{text}"
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn import_keeps_target_under_xdg_config_source_dir() {
    let dir = temp_tree(
        "xdg-source-dir",
        &[
            ("nvim/init.lua", "return 1\n"),
            (
                "a.nix",
                "{ generators, ... }: { text = builtins.readFile ./nvim/init.lua; }\n",
            ),
            ("b.nix", "{ xdg.configFile.\"nvim\".source = ./nvim; }\n"),
        ],
    );
    let out = run_in(&dir, &["."]);
    let text = stdout(&out);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{text}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        dir.join("nvim/init.lua").exists(),
        "nvim/init.lua must not be deleted when xdg.configFile.nvim.source = ./nvim"
    );
    assert!(
        text.contains("may be referenced dynamically"),
        "expected dynamic-dir keep reason, got:\n{text}"
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[cfg(unix)]
#[test]
fn import_reference_walk_tolerates_unreadable_dirs_and_non_utf8_files() {
    use std::os::unix::fs::PermissionsExt;

    let dir = temp_tree(
        "ref-walk-tolerant",
        &[
            ("flake.nix", "{ outputs = _: {}; }\n"),
            ("modules/x.lua", "return 1\n"),
            (
                "modules/a.nix",
                "{ generators, ... }: { text = builtins.readFile ./x.lua; }\n",
            ),
            (
                "modules/b.nix",
                "{ generators, ... }: { text = builtins.readFile ./x.lua; }\n",
            ),
        ],
    );
    let restricted = dir.join("restricted");
    std::fs::create_dir(&restricted).unwrap();
    std::fs::write(restricted.join("secret.nix"), "{}\n").unwrap();
    std::fs::set_permissions(&restricted, std::fs::Permissions::from_mode(0o000)).unwrap();
    let actually_unreadable = std::fs::read_dir(&restricted).is_err();
    let out_unreadable = run_in(&dir, &["--dry-run", "modules"]);
    std::fs::set_permissions(&restricted, std::fs::Permissions::from_mode(0o755)).unwrap();
    std::fs::write(dir.join("bad.nix"), b"\xff\xfe unrelated\n").unwrap();
    let out_readable = run_in(&dir, &["--dry-run", "modules"]);

    if actually_unreadable {
        let text = stdout(&out_unreadable);
        assert_eq!(
            out_unreadable.status.code(),
            Some(0),
            "{text}\n{}",
            String::from_utf8_lossy(&out_unreadable.stderr)
        );
        assert!(
            text.contains("reference scan incomplete"),
            "expected incomplete reference scan to keep target safely, got:\n{text}"
        );
    }

    let text_readable = stdout(&out_readable);
    assert_eq!(
        out_readable.status.code(),
        Some(0),
        "{text_readable}\n{}",
        String::from_utf8_lossy(&out_readable.stderr)
    );
    assert!(
        text_readable.contains("read by several modules"),
        "expected unrelated non-UTF-8 file not to block import, got:\n{text_readable}"
    );

    std::fs::write(dir.join("bad.nix"), b"\xff\xfe ./modules/x.lua\n").unwrap();
    let out2 = run_in(&dir, &["--dry-run", "modules"]);
    let text2 = stdout(&out2);
    assert_eq!(
        out2.status.code(),
        Some(0),
        "{text2}\n{}",
        String::from_utf8_lossy(&out2.stderr)
    );
    assert!(
        text2.contains("may be referenced by a file with syntax errors"),
        "expected non-UTF-8 file mentioning x.lua to protect it, got:\n{text2}"
    );

    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn import_scans_strictixignore_files_for_references() {
    let dir = temp_tree(
        "strictixignore-ref",
        &[
            ("flake.nix", "{ outputs = _: {}; }\n"),
            (".strictixignore", "hosts/\n"),
            ("modules/x.lua", "return 1\n"),
            (
                "modules/a.nix",
                "{ generators, ... }: { text = builtins.readFile ./x.lua; }\n",
            ),
            (
                "hosts/legacy.nix",
                "{ text = builtins.readFile ../modules/x.lua; }\n",
            ),
        ],
    );
    let out = run_in(&dir, &["modules"]);
    let text = stdout(&out);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{text}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        dir.join("modules/x.lua").exists(),
        "x.lua must not be deleted when ignored hosts/legacy.nix references it"
    );
    assert!(
        text.contains("kept") && text.contains("hosts/legacy.nix"),
        "expected kept reason mentioning hosts/legacy.nix, got:\n{text}"
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn import_keeps_target_when_dir_is_bound_via_let_or_self() {
    let dir = temp_tree(
        "let-dir-binding",
        &[
            ("nvim/init.lua", "return 1\n"),
            (
                "a.nix",
                "{ generators, ... }: { text = builtins.readFile ./nvim/init.lua; }\n",
            ),
            (
                "b.nix",
                "let nvimDir = ./nvim; in { xdg.configFile.\"nvim\".source = nvimDir; }\n",
            ),
        ],
    );
    let out = run_in(&dir, &["."]);
    let text = stdout(&out);
    assert_eq!(out.status.code(), Some(0), "{text}");
    assert!(dir.join("nvim/init.lua").exists());
    assert!(text.contains("may be referenced dynamically"), "{text}");
    std::fs::remove_dir_all(dir).unwrap();

    for (name, flake) in [
        (
            "self-interp",
            "{ outputs = { self, ... }: { text = builtins.readFile \"${self}/modules/x.lua\"; }; }\n",
        ),
        (
            "self-src",
            "{ outputs = { self, ... }: { src = self; }; }\n",
        ),
    ] {
        let dir = temp_tree(
            name,
            &[
                ("flake.nix", flake),
                ("modules/x.lua", "return 1\n"),
                (
                    "modules/a.nix",
                    "{ generators, ... }: { text = builtins.readFile ./x.lua; }\n",
                ),
            ],
        );
        let out = run_in(&dir, &["--dry-run", "modules"]);
        let text = stdout(&out);
        assert_eq!(out.status.code(), Some(0), "{name}: {text}");
        assert!(dir.join("modules/x.lua").exists());
        assert!(text.contains("may be referenced dynamically"), "{name}: {text}");
        std::fs::remove_dir_all(dir).unwrap();
    }
}

#[test]
fn import_self_detection_ignores_attribute_selects_and_shadowed_self() {
    let flakes = [
        (
            "self-short-rev",
            "{ outputs = { self, ... }: { version = \"1.0-${self.shortRev or \"dirty\"}\"; }; }\n",
        ),
        (
            "self-package-select",
            "{ outputs = { self, ... }: { checks.x.build = { src = self.packages.x.default; }; }; }\n",
        ),
        (
            "self-fixpoint-param",
            "{ outputs = _: { lib = self: { src = self; path = \"${self}/x\"; }; }; }\n",
        ),
        (
            "self-has-attr",
            "{ outputs = { self, ... }: { src = if self ? rev then 1 else 2; }; }\n",
        ),
    ];
    for (name, flake) in flakes {
        let dir = temp_tree(
            name,
            &[
                ("flake.nix", flake),
                ("modules/x.lua", "return 1\n"),
                (
                    "modules/a.nix",
                    "{ generators, ... }: { text = builtins.readFile ./x.lua; }\n",
                ),
            ],
        );
        let out = run_in(&dir, &["--dry-run", "modules"]);
        let text = format!("{}{}", stdout(&out), String::from_utf8_lossy(&out.stderr));
        assert!(
            text.contains("x.lua") || text.contains("running nix eval"),
            "{name}: {text}"
        );
        assert!(
            !text.contains("may be referenced dynamically"),
            "{name}: {text}"
        );
        std::fs::remove_dir_all(dir).unwrap();
    }
}

#[test]
fn import_self_detection_catches_source_values() {
    let flakes = [
        (
            "self-out-path",
            "{ outputs = { self, ... }: { t = builtins.readFile \"${self.outPath}/modules/x.lua\"; }; }\n",
        ),
        (
            "inputs-self-plus",
            "{ outputs = inputs: { t = builtins.readFile (inputs.self + \"/modules/x.lua\"); }; }\n",
        ),
        (
            "self-clean-source",
            "{ outputs = { self, lib, ... }: { s = lib.cleanSource self; }; }\n",
        ),
        (
            "self-to-string",
            "{ outputs = { self, ... }: { t = \"${toString self}/modules\"; }; }\n",
        ),
        (
            "inputs-self-inside-self-lambda",
            "{ outputs = inputs: { lib = self: { t = builtins.readFile (inputs.self + \"/modules/x.lua\"); }; }; }\n",
        ),
        (
            "self-source-info",
            "{ outputs = { self, ... }: { t = \"${self.sourceInfo}/modules\"; }; }\n",
        ),
        (
            "self-src-list",
            "{ outputs = { self, ... }: { srcs = [ self ]; }; }\n",
        ),
    ];
    for (name, flake) in flakes {
        let dir = temp_tree(
            name,
            &[
                ("flake.nix", flake),
                ("modules/x.lua", "return 1\n"),
                (
                    "modules/a.nix",
                    "{ generators, ... }: { text = builtins.readFile ./x.lua; }\n",
                ),
            ],
        );
        let out = run_in(&dir, &["--dry-run", "modules"]);
        let text = stdout(&out);
        assert!(dir.join("modules/x.lua").exists());
        assert!(
            text.contains("may be referenced dynamically"),
            "{name}: {text}"
        );
        std::fs::remove_dir_all(dir).unwrap();
    }
}

#[test]
fn import_allows_directory_module_imports() {
    for (name, parent) in [
        ("dir-imports-list", "{ imports = [ ./sub ]; }\n"),
        ("dir-imports-concat", "{ imports = [ ] ++ [ ./sub ]; }\n"),
        ("dir-import-call", "{ x = import ./sub; }\n"),
        (
            "dir-call-package",
            "{ pkgs, ... }: { x = pkgs.callPackage ./sub { }; }\n",
        ),
    ] {
        let dir = temp_tree(
            name,
            &[
                ("parent.nix", parent),
                ("sub/x.lua", "return 1\n"),
                (
                    "sub/default.nix",
                    "{ generators, ... }: { text = builtins.readFile ./x.lua; }\n",
                ),
            ],
        );
        let out = run_in(&dir, &["--dry-run", "."]);
        let text = format!("{}{}", stdout(&out), String::from_utf8_lossy(&out.stderr));
        assert!(
            text.contains("x.lua") || text.contains("running nix eval"),
            "{name}: {text}"
        );
        assert!(
            !text.contains("may be referenced dynamically"),
            "{name}: {text}"
        );
        std::fs::remove_dir_all(dir).unwrap();
    }
}
