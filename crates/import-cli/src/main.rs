#[cfg(target_env = "musl")]
#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

mod import;
mod nix_util;
mod walk;

use std::path::PathBuf;
use std::process::ExitCode;

struct Args {
    paths: Vec<PathBuf>,
    generators: Option<String>,
    split: bool,
    dry_run: bool,
    help: bool,
    version: bool,
}

fn usage() -> &'static str {
    "strictix-import — inline source files into Nix generator calls

USAGE:
    strictix-import [PATH...] [OPTIONS]

OPTIONS:
    -h, --help            Print this help
    -V, --version         Print version
    --generators EXPR     Nix expression for the finix generators
                          (default: the current flake's nix-generators lib)
    --split               Write each tree to `<file>.nix` beside the source
                          and import it, instead of inlining it
    --dry-run             Show what would change without writing
"
}

fn usage_error(message: &str) -> ExitCode {
    eprintln!("error: {message}\n\n{}", usage());
    ExitCode::FAILURE
}

fn next_value(args: &[String], i: &mut usize, flag: &str) -> Result<String, String> {
    if *i + 1 >= args.len() {
        return Err(format!("flag '{flag}' requires a value"));
    }
    *i += 1;
    Ok(args[*i].clone())
}

fn parse(args: &[String]) -> Result<Args, String> {
    let mut paths = Vec::new();
    let mut generators = None;
    let mut split = false;
    let mut dry_run = false;
    let mut help = false;
    let mut version = false;

    let mut i = 0;
    let mut after_double_dash = false;
    while i < args.len() {
        let arg = &args[i];
        if !after_double_dash && arg == "--" {
            after_double_dash = true;
            i += 1;
            continue;
        }
        if !after_double_dash && arg.starts_with('-') && arg != "-" {
            match arg.as_str() {
                "-h" | "--help" => help = true,
                "-V" | "--version" => version = true,
                "--generators" => generators = Some(next_value(args, &mut i, "--generators")?),
                "--split" => split = true,
                "--dry-run" => dry_run = true,
                other => return Err(format!("unknown flag '{other}'")),
            }
            i += 1;
            continue;
        }
        paths.push(PathBuf::from(arg));
        i += 1;
    }

    Ok(Args {
        paths,
        generators,
        split,
        dry_run,
        help,
        version,
    })
}

fn main() -> ExitCode {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    let parsed = match parse(&argv) {
        Ok(parsed) => parsed,
        Err(message) => return usage_error(&message),
    };
    if parsed.help {
        print!("{}", usage());
        return ExitCode::SUCCESS;
    }
    if parsed.version {
        println!("strictix-import {}", env!("CARGO_PKG_VERSION"));
        return ExitCode::SUCCESS;
    }
    let root = parsed
        .paths
        .first()
        .cloned()
        .unwrap_or_else(|| PathBuf::from("."));
    let options = import::Options {
        root,
        paths: parsed.paths,
        generators: parsed.generators,
        dry_run: parsed.dry_run,
        split: parsed.split,
    };
    let report = match import::run(&options) {
        Ok(report) => report,
        Err(message) => {
            eprintln!("error: {message}");
            return ExitCode::FAILURE;
        }
    };
    let mut counts: std::collections::BTreeMap<&str, usize> = std::collections::BTreeMap::new();
    for (language, _) in &report.inlined {
        *counts.entry(language.as_str()).or_default() += 1;
    }
    let languages: Vec<String> = counts
        .iter()
        .map(|(language, count)| format!("{language} {count}"))
        .collect();
    println!(
        "inlined {} files into {} modules ({}); deleted {} files",
        report.inlined.len(),
        report.modules.len(),
        if languages.is_empty() {
            "nothing to convert".to_owned()
        } else {
            languages.join(", ")
        },
        report.deleted.len()
    );
    for (file, reason) in &report.kept {
        println!("kept {}: {reason}", file.display());
    }
    ExitCode::SUCCESS
}
