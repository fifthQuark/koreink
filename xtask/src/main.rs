// SPDX-License-Identifier: MIT OR Apache-2.0
//! Repository checks that Rust's own tools cannot do. Run with `cargo xtask check`.
//!
//! - **license**: every source file starts with the SPDX line (docs/14).
//! - **text**: no text for people written in code (docs/15). A string literal with letters in
//!   `print!`, `println!`, `eprint!`, `eprintln!`, `format!`, `write!` or `writeln!` fails, unless
//!   the line or the one before it has `// text-check: not for people`. Files under `tests/`,
//!   `benches/` and `examples/`, and everything after `#[cfg(test)]`, are skipped.
//! - **messages**: every `tr!` id exists in English, every English message is used and has a
//!   comment, `tr!` arguments match the message's placeholders, and every other language parses and
//!   uses the same placeholders as English.
//!
//! This is a developer tool: its own output is English and is not translated.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use fluent_syntax::ast;

const SPDX: &str = "SPDX-License-Identifier: MIT OR Apache-2.0";
const EXEMPT: &str = "text-check: not for people";
const TEXT_MACROS: [&str; 7] = [
    "print", "println", "eprint", "eprintln", "format", "write", "writeln",
];
const SKIP_DIRS: [&str; 6] = [
    ".git",
    "target",
    "docs",
    "fuzz/target",
    "fuzz/corpus",
    "fuzz/artifacts",
];

fn main() -> ExitCode {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .map(Path::to_path_buf);
    let Some(root) = root else {
        eprintln!("xtask: cannot find the repository root");
        return ExitCode::FAILURE;
    };
    let which: Vec<String> = std::env::args().skip(1).collect();
    let all = which.is_empty() || which == ["check"];
    let run = |name: &str| all || which.iter().any(|w| w == name);
    let mut problems = Vec::new();
    let files = walk(&root);
    if run("license") {
        check_license(&root, &files, &mut problems);
    }
    if run("text") {
        check_text(&root, &files, &mut problems);
    }
    if run("messages") {
        check_messages(&root, &files, &mut problems);
    }
    for p in &problems {
        eprintln!("{p}");
    }
    if problems.is_empty() {
        ExitCode::SUCCESS
    } else {
        eprintln!("xtask: {} problem(s)", problems.len());
        ExitCode::FAILURE
    }
}

fn walk(root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let rel = rel(root, &path);
            if path.is_dir() {
                let skip = SKIP_DIRS.iter().any(|s| rel == *s) || rel.starts_with("target-");
                if !skip {
                    stack.push(path);
                }
            } else {
                out.push(path);
            }
        }
    }
    out.sort();
    out
}

fn rel(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .into_owned()
}

// ---------------------------------------------------------------- license

fn needs_license(path: &Path) -> bool {
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default();
    if name == "Cargo.lock" {
        return false;
    }
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default();
    matches!(
        ext,
        "rs" | "toml" | "sh" | "ftl" | "yml" | "yaml" | "py" | "ini"
    ) || name.starts_with("Containerfile")
}

fn check_license(root: &Path, files: &[PathBuf], problems: &mut Vec<String>) {
    for path in files.iter().filter(|p| needs_license(p)) {
        let Ok(text) = std::fs::read_to_string(path) else {
            continue;
        };
        let head: Vec<&str> = text.lines().take(3).collect();
        if !head.iter().any(|l| l.contains(SPDX)) {
            problems.push(format!("{}: first lines lack `{SPDX}`", rel(root, path)));
        }
    }
}

// ---------------------------------------------------------------- text

fn is_product_rust(rel: &str) -> bool {
    rel.ends_with(".rs")
        && !rel.starts_with("xtask/")
        && !rel
            .split('/')
            .any(|part| matches!(part, "tests" | "benches" | "examples"))
}

fn check_text(root: &Path, files: &[PathBuf], problems: &mut Vec<String>) {
    for path in files {
        let rel = rel(root, path);
        if !is_product_rust(&rel) {
            continue;
        }
        let Ok(source) = std::fs::read_to_string(path) else {
            continue;
        };
        for (line, literal) in text_literals(&source) {
            problems.push(format!(
                "{rel}:{line}: text for people in code: \"{literal}\". Use tr! and locales/en/koreink.ftl, \
                 or mark the line `// {EXEMPT}`"
            ));
        }
    }
}

/// Literals with letters in the formatting macros, as (line, literal).
fn text_literals(source: &str) -> Vec<(usize, String)> {
    let lines: Vec<&str> = source.lines().collect();
    let cut = lines
        .iter()
        .position(|l| l.trim() == "#[cfg(test)]")
        .unwrap_or(lines.len());
    let code = lines.get(..cut).unwrap_or_default().join("\n");
    let mut found = Vec::new();
    for name in TEXT_MACROS {
        let needle = format!("{name}!(");
        let mut from = 0;
        while let Some(at) = code.get(from..).and_then(|rest| rest.find(&needle)) {
            let start = from + at;
            from = start + needle.len();
            let before = code.get(..start).and_then(|b| b.chars().last());
            if before.is_some_and(|c| c.is_alphanumeric() || c == '_') {
                continue; // `eprintln!(` also contains `println!(`
            }
            let mut args = code.get(from..).unwrap_or_default();
            if name.starts_with("write") {
                let Some(comma) = top_level_comma(args) else {
                    continue;
                };
                args = args.get(comma + 1..).unwrap_or_default();
            }
            let Some(literal) = leading_literal(args) else {
                continue;
            };
            if !has_words(&literal) {
                continue;
            }
            let line = code.get(..start).map_or(0, |b| b.matches('\n').count());
            let exempt = [Some(line), line.checked_sub(1)]
                .into_iter()
                .flatten()
                .any(|i| lines.get(i).is_some_and(|l| l.contains(EXEMPT)));
            if !exempt {
                found.push((line + 1, literal));
            }
        }
    }
    found.sort();
    found
}

fn top_level_comma(s: &str) -> Option<usize> {
    let mut depth = 0i32;
    let mut in_str = false;
    let mut escaped = false;
    for (i, c) in s.char_indices() {
        if in_str {
            match (escaped, c) {
                (true, _) => escaped = false,
                (false, '\\') => escaped = true,
                (false, '"') => in_str = false,
                _ => {}
            }
            continue;
        }
        match c {
            '"' => in_str = true,
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth -= 1,
            ',' if depth == 0 => return Some(i),
            _ => {}
        }
        if depth < 0 {
            return None;
        }
    }
    None
}

/// The string literal at the start of `s`, after spaces, with escapes kept as written.
fn leading_literal(s: &str) -> Option<String> {
    let s = s.trim_start();
    let body = s.strip_prefix('"')?;
    let mut out = String::new();
    let mut escaped = false;
    for c in body.chars() {
        match (escaped, c) {
            (true, _) => {
                out.push(c);
                escaped = false;
            }
            (false, '\\') => {
                out.push(c);
                escaped = true;
            }
            (false, '"') => return Some(out),
            _ => out.push(c),
        }
    }
    None
}

/// Whether a literal has letters outside `{placeholders}` and escapes such as `\u{202E}`.
fn has_words(literal: &str) -> bool {
    let mut chars = literal.chars().peekable();
    let mut depth = 0;
    while let Some(c) = chars.next() {
        match c {
            '\\' => {
                if chars.next() == Some('u') && chars.peek() == Some(&'{') {
                    for d in chars.by_ref() {
                        if d == '}' {
                            break;
                        }
                    }
                }
            }
            '{' if chars.peek() == Some(&'{') => {
                chars.next();
            }
            '{' => depth += 1,
            '}' if depth > 0 => depth -= 1,
            c if depth == 0 && c.is_alphabetic() => return true,
            _ => {}
        }
    }
    false
}

// ---------------------------------------------------------------- messages

struct MessageInfo {
    variables: BTreeSet<String>,
    has_comment: bool,
}

fn parse_ftl(path: &Path, rel: &str, problems: &mut Vec<String>) -> BTreeMap<String, MessageInfo> {
    let mut out = BTreeMap::new();
    let Ok(source) = std::fs::read_to_string(path) else {
        problems.push(format!("{rel}: cannot read"));
        return out;
    };
    let resource = match fluent_syntax::parser::parse(source.as_str()) {
        Ok(r) => r,
        Err((r, errors)) => {
            for e in errors {
                problems.push(format!(
                    "{rel}: Fluent error {:?} at bytes {:?}",
                    e.kind, e.pos
                ));
            }
            r
        }
    };
    for entry in resource.body {
        if let ast::Entry::Message(m) = entry {
            let mut variables = BTreeSet::new();
            if let Some(value) = &m.value {
                pattern_variables(value, &mut variables);
            }
            for attribute in &m.attributes {
                pattern_variables(&attribute.value, &mut variables);
            }
            let info = MessageInfo {
                variables,
                has_comment: m.comment.is_some(),
            };
            out.insert(m.id.name.to_owned(), info);
        }
    }
    out
}

fn pattern_variables(pattern: &ast::Pattern<&str>, out: &mut BTreeSet<String>) {
    for element in &pattern.elements {
        if let ast::PatternElement::Placeable { expression } = element {
            expression_variables(expression, out);
        }
    }
}

fn expression_variables(expression: &ast::Expression<&str>, out: &mut BTreeSet<String>) {
    match expression {
        ast::Expression::Inline(inline) => inline_variables(inline, out),
        ast::Expression::Select { selector, variants } => {
            inline_variables(selector, out);
            for variant in variants {
                pattern_variables(&variant.value, out);
            }
        }
    }
}

fn inline_variables(inline: &ast::InlineExpression<&str>, out: &mut BTreeSet<String>) {
    match inline {
        ast::InlineExpression::VariableReference { id } => {
            out.insert(id.name.to_owned());
        }
        ast::InlineExpression::Placeable { expression } => expression_variables(expression, out),
        ast::InlineExpression::FunctionReference { arguments, .. } => {
            call_variables(arguments, out)
        }
        ast::InlineExpression::TermReference {
            arguments: Some(arguments),
            ..
        } => call_variables(arguments, out),
        _ => {}
    }
}

fn call_variables(arguments: &ast::CallArguments<&str>, out: &mut BTreeSet<String>) {
    for p in &arguments.positional {
        inline_variables(p, out);
    }
    for n in &arguments.named {
        inline_variables(&n.value, out);
    }
}

/// Every `tr!(text, "id", name = value, ...)` in the code: (file:line, id, argument names).
fn tr_calls(source: &str) -> Vec<(usize, String, BTreeSet<String>)> {
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(at) = source.get(from..).and_then(|rest| rest.find("tr!(")) {
        let start = from + at;
        from = start + 4;
        if source
            .get(..start)
            .and_then(|b| b.chars().last())
            .is_some_and(|c| c.is_alphanumeric() || c == '_')
        {
            continue;
        }
        let rest = source.get(from..).unwrap_or_default();
        let Some(comma) = top_level_comma(rest) else {
            continue;
        };
        let after = rest.get(comma + 1..).unwrap_or_default();
        let Some(id) = leading_literal(after) else {
            continue;
        };
        // Arguments: `name = value` pairs up to the closing parenthesis.
        let args_start = after.find('"').map_or(0, |q| q + id.len() + 2);
        let mut names = BTreeSet::new();
        let mut tail = after.get(args_start..).unwrap_or_default();
        while let Some(comma) = top_level_comma(tail) {
            tail = tail.get(comma + 1..).unwrap_or_default();
            let name: String = tail
                .trim_start()
                .chars()
                .take_while(|c| c.is_alphanumeric() || *c == '_')
                .collect();
            let is_arg = tail
                .trim_start()
                .get(name.len()..)
                .is_some_and(|r| r.trim_start().starts_with('='));
            if !name.is_empty() && is_arg {
                names.insert(name);
            }
        }
        let line = source.get(..start).map_or(0, |b| b.matches('\n').count()) + 1;
        out.push((line, id, names));
    }
    out
}

fn check_messages(root: &Path, files: &[PathBuf], problems: &mut Vec<String>) {
    let english_path = root.join("locales/en/koreink.ftl");
    let english = parse_ftl(&english_path, "locales/en/koreink.ftl", problems);
    let mut used = BTreeSet::new();
    for path in files {
        let rel = rel(root, path);
        if !rel.ends_with(".rs") || rel.starts_with("xtask/") {
            continue;
        }
        let Ok(source) = std::fs::read_to_string(path) else {
            continue;
        };
        let is_macro_definition = rel.ends_with("koreink-text/src/lib.rs");
        for (line, id, names) in tr_calls(&source) {
            used.insert(id.clone());
            let Some(info) = english.get(&id) else {
                if !is_macro_definition {
                    problems.push(format!(
                        "{rel}:{line}: message `{id}` is not in locales/en/koreink.ftl"
                    ));
                }
                continue;
            };
            if names != info.variables {
                problems.push(format!(
                    "{rel}:{line}: `{id}` is given {names:?}, but its English text uses {:?}",
                    info.variables
                ));
            }
        }
    }
    for (id, info) in &english {
        if !used.contains(id) {
            problems.push(format!(
                "locales/en/koreink.ftl: message `{id}` is never used"
            ));
        }
        if !info.has_comment {
            problems.push(format!(
                "locales/en/koreink.ftl: message `{id}` has no comment saying where it appears"
            ));
        }
    }
    for path in files {
        let rel = rel(root, path);
        if !rel.starts_with("locales/") || !rel.ends_with(".ftl") || rel == "locales/en/koreink.ftl"
        {
            continue;
        }
        for (id, info) in parse_ftl(path, &rel, problems) {
            match english.get(&id) {
                None => problems.push(format!("{rel}: message `{id}` is not in English")),
                Some(en) if en.variables != info.variables => problems.push(format!(
                    "{rel}: `{id}` uses {:?}, but English uses {:?}",
                    info.variables, en.variables
                )),
                Some(_) => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_text_in_code() {
        let src =
            "fn f() {\n    println!(\"Hello {}\", x);\n    eprintln!(\"{}\", tr!(t, \"a\"));\n}\n";
        assert_eq!(text_literals(src), vec![(2, "Hello {}".to_owned())]);
    }

    #[test]
    fn write_skips_its_first_argument() {
        let src = "write!(f, \"{x}: {y:?}\")?;\nwriteln!(out, \"Bad value\")?;\n";
        assert_eq!(text_literals(src), vec![(2, "Bad value".to_owned())]);
    }

    #[test]
    fn exemption_and_test_code() {
        let src = "// text-check: not for people\nformat!(\"cache-{id}\");\n#[cfg(test)]\nmod t { fn f() { println!(\"x\"); } }\n";
        assert!(text_literals(src).is_empty());
    }

    #[test]
    fn escapes_and_placeholders_are_not_words() {
        assert!(!has_words("\\u{202E}{s}\\u{202C}"));
        assert!(!has_words("{origin}: {e:?}"));
        assert!(has_words("{{literal}} braces"));
    }

    #[test]
    fn finds_tr_calls_and_arguments() {
        let src = "let a = tr!(text, \"one\");\nlet b = tr!(self.text, \"two\", version = v, name = f(a, b));\n";
        let calls = tr_calls(src);
        assert_eq!(calls[0], (1, "one".to_owned(), BTreeSet::new()));
        let names: BTreeSet<String> = ["name", "version"]
            .iter()
            .map(|s| (*s).to_owned())
            .collect();
        assert_eq!(calls[1], (2, "two".to_owned(), names));
    }
}
