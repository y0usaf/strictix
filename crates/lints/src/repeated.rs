use std::collections::{HashMap, HashSet};

use strictix_core::config::LintConfig;
use strictix_core::project::ProjectContext;
use strictix_core::semantic::SemanticModel;
use strictix_syntax::{parse, SyntaxNode, TextRange};

use crate::config_file_rules::relative;

pub(crate) struct Site {
    pub file: usize,
    pub range: TextRange,
    pub name: String,
}

pub(crate) fn current_index(model: &SemanticModel, project: &ProjectContext) -> Option<usize> {
    let files = project.sources();
    files
        .iter()
        .position(|f| model.path() == Some(f.path.as_path()))
        .or_else(|| files.iter().position(|f| f.source == model.source()))
}

pub(crate) fn repeated(
    project: &ProjectContext,
    config: &LintConfig,
    code: &str,
    mut extract: impl FnMut(&str, &SyntaxNode) -> Vec<(String, TextRange, String)>,
    message: impl Fn(&str, &Site, usize, &str) -> String,
) -> Vec<Vec<(TextRange, String)>> {
    let files = project.sources();
    let min = config.setting_usize(code, "min-modules").unwrap_or(4);
    let mut by_key: HashMap<String, Vec<Site>> = HashMap::new();
    let mut lines: Vec<Vec<usize>> = Vec::new();
    for (file, entry) in files.iter().enumerate() {
        let source = entry.source.as_str();
        lines.push(
            std::iter::once(0)
                .chain(source.match_indices('\n').map(|(i, _)| i + 1))
                .collect(),
        );
        if config.is_generated(&entry.path) {
            continue;
        }
        let tree = parse(source);
        if tree.error_nodes().next().is_some() {
            continue;
        }
        let mut seen = HashSet::new();
        for (key, range, name) in extract(source, &tree) {
            if seen.insert(key.clone()) {
                by_key
                    .entry(key)
                    .or_default()
                    .push(Site { file, range, name });
            }
        }
    }
    let mut findings = vec![Vec::new(); files.len()];
    let place = |site: &Site, from: usize| {
        let line = lines[site.file].partition_point(|&start| start <= site.range.start() as usize);
        if site.file == from {
            format!("line {line}")
        } else {
            format!(
                "{}:{line}",
                relative(&files[from].path, &files[site.file].path).display()
            )
        }
    };
    for (key, sites) in &by_key {
        if sites.len() < min {
            continue;
        }
        for site in sites {
            let shown: Vec<String> = sites
                .iter()
                .filter(|other| !std::ptr::eq(*other, site))
                .take(3)
                .map(|other| place(other, site.file))
                .collect();
            let more = sites.len() - 1 - shown.len();
            let others = if more > 0 {
                format!("{} and {more} more", shown.join(", "))
            } else {
                shown.join(", ")
            };
            findings[site.file].push((site.range, message(key, site, sites.len() - 1, &others)));
        }
    }
    for file in &mut findings {
        file.sort_by_key(|(range, _)| (range.start(), range.end()));
    }
    findings
}
