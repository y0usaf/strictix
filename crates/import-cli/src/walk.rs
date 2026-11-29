use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

fn is_default_skipped(name: &str) -> bool {
    name == ".git" || name == "target" || name == "result" || name.starts_with("result-")
}

pub fn collect_nix_files(paths: &[PathBuf]) -> Result<Vec<PathBuf>, String> {
    let mut out = Vec::new();
    for path in paths {
        if !path.exists() {
            return Err(format!("path does not exist: {}", path.display()));
        }
        if path.is_dir() {
            walk_nix_dir(path, &mut out)?;
        } else if path.extension().is_some_and(|ext| ext == "nix") {
            out.push(path.clone());
        }
    }
    out.sort();
    Ok(out)
}

fn walk_nix_dir(dir: &Path, out: &mut Vec<PathBuf>) -> Result<(), String> {
    let entries =
        fs::read_dir(dir).map_err(|e| format!("cannot read directory {}: {e}", dir.display()))?;
    for entry in entries {
        let entry = entry.map_err(|e| format!("cannot read directory {}: {e}", dir.display()))?;
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if is_default_skipped(&name) {
            continue;
        }
        let file_type = entry
            .file_type()
            .map_err(|e| format!("cannot stat {}: {e}", path.display()))?;
        if file_type.is_dir() {
            walk_nix_dir(&path, out)?;
        } else if file_type.is_file() && path.extension().is_some_and(|ext| ext == "nix") {
            out.push(path);
        }
    }
    Ok(())
}

const MAX_REF_WALK_DIRS: usize = 50_000;

fn is_ref_walk_skipped(name: &str) -> bool {
    is_default_skipped(name)
        || matches!(
            name,
            "node_modules" | ".direnv" | ".venv" | "venv" | "__pycache__" | ".cache"
        )
}

pub fn collect_nix_files_best_effort(paths: &[PathBuf]) -> (Vec<PathBuf>, Option<String>) {
    let mut out = Vec::new();
    let mut visited_dirs = 0usize;
    let mut visited_canon_dirs: HashSet<PathBuf> = HashSet::new();
    let mut incomplete = None;
    for path in paths {
        if !path.is_dir() {
            if path.is_file() && path.extension().is_some_and(|ext| ext == "nix") {
                out.push(path.clone());
            }
            continue;
        }
        if let Ok(canon) = fs::canonicalize(path) {
            if !visited_canon_dirs.insert(canon) {
                continue;
            }
        }
        walk_nix_best_effort(
            path,
            &mut out,
            &mut visited_dirs,
            &mut visited_canon_dirs,
            &mut incomplete,
        );
    }
    out.sort();
    (out, incomplete)
}

fn walk_nix_best_effort(
    dir: &Path,
    out: &mut Vec<PathBuf>,
    visited_dirs: &mut usize,
    visited_canon_dirs: &mut HashSet<PathBuf>,
    incomplete: &mut Option<String>,
) {
    if *visited_dirs >= MAX_REF_WALK_DIRS {
        if incomplete.is_none() {
            *incomplete = Some(format!("directory limit reached at {}", dir.display()));
        }
        return;
    }
    *visited_dirs += 1;
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) => {
            if incomplete.is_none() {
                *incomplete = Some(format!("cannot read {}: {e}", dir.display()));
            }
            return;
        }
    };
    for entry in entries {
        let entry = match entry {
            Ok(entry) => entry,
            Err(e) => {
                if incomplete.is_none() {
                    *incomplete = Some(format!("cannot read {}: {e}", dir.display()));
                }
                continue;
            }
        };
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if is_ref_walk_skipped(&name) {
            continue;
        }
        let file_type = match entry.file_type() {
            Ok(ft) => ft,
            Err(e) => {
                if incomplete.is_none() {
                    *incomplete = Some(format!("cannot stat {}: {e}", path.display()));
                }
                continue;
            }
        };
        if file_type.is_dir() {
            if let Ok(canon) = fs::canonicalize(&path) {
                if !visited_canon_dirs.insert(canon) {
                    continue;
                }
            }
            walk_nix_best_effort(&path, out, visited_dirs, visited_canon_dirs, incomplete);
        } else if file_type.is_file() {
            if path.extension().is_some_and(|ext| ext == "nix") {
                out.push(path);
            }
        } else if file_type.is_symlink() {
            match fs::metadata(&path) {
                Ok(meta) if meta.is_dir() => match fs::canonicalize(&path) {
                    Ok(canon) => {
                        if visited_canon_dirs.insert(canon) {
                            walk_nix_best_effort(
                                &path,
                                out,
                                visited_dirs,
                                visited_canon_dirs,
                                incomplete,
                            );
                        }
                    }
                    Err(e) => {
                        if incomplete.is_none() {
                            *incomplete = Some(format!("cannot resolve {}: {e}", path.display()));
                        }
                    }
                },
                Ok(meta) if meta.is_file() => {
                    if path.extension().is_some_and(|ext| ext == "nix") {
                        out.push(path);
                    }
                }
                Ok(_) => {}
                Err(e) => {
                    if path.extension().is_some_and(|ext| ext == "nix") && incomplete.is_none() {
                        *incomplete = Some(format!("cannot stat {}: {e}", path.display()));
                    }
                }
            }
        }
    }
}
