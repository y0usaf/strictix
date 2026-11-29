use std::path::Path;
use std::process::Command;

pub(crate) fn nix_string(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '$' if chars.peek() == Some(&'{') => out.push_str("\\$"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn formatter_system(root: &Path) -> Result<Option<String>, String> {
    if !root.join("flake.nix").is_file() {
        return Ok(None);
    }
    let flake = nix_string(&format!("path:{}", root.display()));
    let probe = Command::new("nix")
        .args([
            "eval",
            "--impure",
            "--raw",
            "--expr",
            &format!(
                "let flake = builtins.getFlake {flake}; system = builtins.currentSystem; in if flake ? formatter && flake.formatter ? ${{system}} then system else \"\""
            ),
        ])
        .output();
    match probe {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("running nix eval: {e}")),
        Ok(output) if !output.status.success() => Err(format!(
            "evaluating the flake's formatter failed:\n{}",
            String::from_utf8_lossy(&output.stderr)
        )),
        Ok(output) => {
            let system = String::from_utf8_lossy(&output.stdout).trim().to_string();
            Ok((!system.is_empty()).then_some(system))
        }
    }
}

fn run_formatter(root: &Path, system: &str, files: &[String]) -> Result<(), String> {
    let output = Command::new("nix")
        .arg("run")
        .arg(format!("path:{}#formatter.{system}", root.display()))
        .arg("--")
        .args(files)
        .current_dir(root)
        .output()
        .map_err(|e| format!("running the flake formatter: {e}"))?;
    if !output.status.success() {
        return Err(format!(
            "formatting {} failed:\n{}",
            files.join(" "),
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    Ok(())
}

pub(crate) fn format_files(root: &Path, files: &[String]) -> Result<bool, String> {
    if files.is_empty() {
        return Ok(false);
    }
    let Some(system) = formatter_system(root)? else {
        return Ok(false);
    };
    run_formatter(root, &system, files)?;
    Ok(true)
}
