mod css;
mod glsl;
mod javascript;
mod lisp;
mod lua;
mod luau;
mod markdown;
mod nix;
mod patch;
mod python;
mod shell;
mod ts;
mod vbs;

pub use nix::HOLE_BASE;

pub const LANGUAGES: [&str; 11] = [
    "glsl",
    "javascript",
    "lisp",
    "lua",
    "luau",
    "markdown",
    "patch",
    "python",
    "shell",
    "ts",
    "vbs",
];

const BOUND: [&str; 9] = [
    "glsl",
    "ts",
    "luau",
    "lua",
    "python",
    "vbs",
    "javascript",
    "shell",
    "lisp",
];

pub fn expression(language: &str, source: &str, holes: &[String]) -> Result<String, String> {
    match language {
        "glsl" => glsl::import(source, holes),
        "javascript" => javascript::import(source, holes),
        "lisp" => lisp::import(source, holes),
        "lua" => lua::import(source, holes),
        "luau" => luau::import(source, holes),
        "markdown" => markdown::import(source, holes),
        "patch" => patch::import(source, holes),
        "python" => python::import(source, holes),
        "shell" => shell::import(source, holes),
        "ts" => ts::import(source, holes),
        "vbs" => vbs::import(source, holes),
        other => Err(format!(
            "no importer for {other}; known: {}",
            LANGUAGES.join(", ")
        )),
    }
}

pub fn css(source: &str) -> Result<String, String> {
    css::import(source)
}

pub fn bound(language: &str) -> bool {
    BOUND.contains(&language)
}

pub fn constructors(expression: &str) -> Vec<String> {
    nix::identifiers(expression)
        .into_iter()
        .filter(|name| !matches!(name.as_str(), "null" | "true" | "false"))
        .collect()
}

pub(crate) fn named(node: tree_sitter::Node<'_>) -> Vec<tree_sitter::Node<'_>> {
    let mut cursor = node.walk();
    node.named_children(&mut cursor).collect()
}

pub(crate) fn children(node: tree_sitter::Node<'_>) -> Vec<tree_sitter::Node<'_>> {
    let mut cursor = node.walk();
    node.children(&mut cursor).collect()
}

pub(crate) fn token<'t>(
    node: tree_sitter::Node<'t>,
    kind: &str,
) -> Option<tree_sitter::Node<'t>> {
    children(node)
        .into_iter()
        .find(|child| !child.is_named() && child.kind() == kind)
}

pub(crate) fn list(items: &[String]) -> String {
    format!("[{}]", items.join(" "))
}

fn parse(language: &tree_sitter::Language, source: &str) -> Result<tree_sitter::Tree, String> {
    let mut parser = tree_sitter::Parser::new();
    parser.set_language(language).map_err(|e| e.to_string())?;
    let tree = parser.parse(source, None).ok_or("the parser gave up")?;
    if let Some(bad) = first_error(tree.root_node()) {
        let at = bad.start_position().row + 1;
        return Err(format!("line {at}: the grammar does not parse this source"));
    }
    Ok(tree)
}

fn first_error(node: tree_sitter::Node<'_>) -> Option<tree_sitter::Node<'_>> {
    if node.is_error() || node.is_missing() {
        return Some(node);
    }
    if !node.has_error() {
        return None;
    }
    let mut cursor = node.walk();
    let found = node.children(&mut cursor).find_map(first_error);
    found
}

fn line_of(source: &str, offset: usize) -> usize {
    source[..offset].matches('\n').count() + 1
}

fn column_of(source: &str, offset: usize) -> usize {
    offset - source[..offset].rfind('\n').map_or(0, |at| at + 1)
}
