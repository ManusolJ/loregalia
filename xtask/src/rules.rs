use std::fs;
use std::path::{Path, PathBuf};

const AGENTS_MAX_LINES: usize = 120;
const THEME_FILE: &str = "crates/app/src/theme.rs";
const RULE_FILE: &str = "xtask/src/rules.rs";
const REQUIRED_DOCS: [&str; 6] = [
    "docs/ARCHITECTURE.md",
    "docs/DECISIONS.md",
    "docs/DESIGN.md",
    "docs/METADATA.md",
    "docs/PRODUCT.md",
    "docs/ROADMAP.md",
];
const APP_MANIFEST: &str = "crates/app/Cargo.toml";
const NOT_IN_THE_APP: [&str; 2] = ["rusqlite", "ureq"];
const MEMBER_MANIFESTS: [&str; 4] = [
    APP_MANIFEST,
    "crates/core/Cargo.toml",
    RELAY_MANIFEST,
    "xtask/Cargo.toml",
];
const REQUIRED_LINTS: [&str; 10] = [
    "unsafe_code = \"forbid\"",
    "dbg_macro = \"deny\"",
    "expect_used = \"deny\"",
    "indexing_slicing = \"deny\"",
    "panic = \"deny\"",
    "string_slice = \"deny\"",
    "todo = \"deny\"",
    "unimplemented = \"deny\"",
    "unreachable = \"deny\"",
    "unwrap_used = \"deny\"",
];
const RELAY_MANIFEST: &str = "crates/relay/Cargo.toml";
const APP_PACKAGE: &str = "loregalia";
const RAW_COLOR_CALLS: [&str; 4] = ["rgb(0x", "rgba(0x", "hsla(", "hsl("];
const BANNED_IMPORTS: [&str; 2] = ["use gpui_kit::*", "use gpui::"];

pub fn check(root: &Path) -> Vec<String> {
    let mut violations = Vec::new();

    check_core_is_pure(root, &mut violations);
    check_relay(root, &mut violations);
    check_app(root, &mut violations);
    check_lints(root, &mut violations);
    check_agents_file(root, &mut violations);

    for doc in REQUIRED_DOCS {
        if !root.join(doc).is_file() {
            violations.push(format!("{doc}: required document is missing"));
        }
    }

    for folder in ["crates", "xtask"] {
        for path in rust_files(&root.join(folder)) {
            let relative = relative_path(root, &path);
            if let Ok(source) = fs::read_to_string(&path) {
                violations.extend(check_source(&relative, &source));
            }
        }
    }

    violations
}

fn check_core_is_pure(root: &Path, violations: &mut Vec<String>) {
    let manifest = fs::read_to_string(root.join("crates/core/Cargo.toml")).unwrap_or_default();

    if manifest.contains("gpui") {
        violations.push(
            "crates/core/Cargo.toml: loregalia-core must not depend on gpui or gpui-kit".to_owned(),
        );
    }
}

fn check_app(root: &Path, violations: &mut Vec<String>) {
    let manifest = fs::read_to_string(root.join(APP_MANIFEST)).unwrap_or_default();

    violations.extend(check_app_manifest(&manifest));
}

pub fn check_app_manifest(manifest: &str) -> Vec<String> {
    NOT_IN_THE_APP
        .into_iter()
        .filter(|name| manifest.contains(name))
        .map(|name| {
            format!("{APP_MANIFEST}: the app must not use {name}; SQL and HTTP live in core")
        })
        .collect()
}

fn check_lints(root: &Path, violations: &mut Vec<String>) {
    let workspace = fs::read_to_string(root.join("Cargo.toml")).unwrap_or_default();
    violations.extend(check_workspace_lints(&workspace));

    for path in MEMBER_MANIFESTS {
        let manifest = fs::read_to_string(root.join(path)).unwrap_or_default();
        if !inherits_lints(&manifest) {
            violations.push(format!("{path}: needs `[lints]` with `workspace = true`"));
        }
    }
}

pub fn check_workspace_lints(manifest: &str) -> Vec<String> {
    REQUIRED_LINTS
        .into_iter()
        .filter(|lint| !manifest.lines().any(|line| line.trim() == *lint))
        .map(|lint| format!("Cargo.toml: the lint `{lint}` is missing"))
        .collect()
}

pub fn inherits_lints(manifest: &str) -> bool {
    manifest
        .lines()
        .map(str::trim)
        .skip_while(|line| *line != "[lints]")
        .nth(1)
        == Some("workspace = true")
}

fn check_relay(root: &Path, violations: &mut Vec<String>) {
    let Ok(manifest) = fs::read_to_string(root.join(RELAY_MANIFEST)) else {
        return;
    };

    violations.extend(check_relay_manifest(&manifest));
}

pub fn check_relay_manifest(manifest: &str) -> Vec<String> {
    let mut violations = Vec::new();

    if manifest.contains("gpui") {
        violations.push(format!(
            "{RELAY_MANIFEST}: the relay must not depend on gpui or gpui-kit"
        ));
    }

    if manifest.lines().any(depends_on_app) {
        violations.push(format!(
            "{RELAY_MANIFEST}: the relay must not depend on the app crate (crates/app); use loregalia-core"
        ));
    }

    violations
}

fn depends_on_app(line: &str) -> bool {
    let line = line.trim();
    let key = line
        .split(['=', '.', ' ', '['])
        .find(|part| !part.is_empty())
        .unwrap_or_default();
    let table = line
        .strip_prefix('[')
        .and_then(|rest| rest.strip_suffix(']'))
        .and_then(|header| header.rsplit('.').next());
    let renamed_package = format!("package = \"{APP_PACKAGE}\"");

    key == APP_PACKAGE
        || table == Some(APP_PACKAGE)
        || line.contains(&renamed_package)
        || line.contains("crates/app\"")
        || line.contains("\"../app\"")
}

fn check_agents_file(root: &Path, violations: &mut Vec<String>) {
    let Ok(agents) = fs::read_to_string(root.join("AGENTS.md")) else {
        violations.push("AGENTS.md: file is missing".to_owned());

        return;
    };

    let lines = agents.lines().count();
    if lines > AGENTS_MAX_LINES {
        violations.push(format!(
            "AGENTS.md: {lines} lines, limit is {AGENTS_MAX_LINES}; move detail into docs/"
        ));
    }
}

pub fn check_source(path: &str, source: &str) -> Vec<String> {
    let mut violations = Vec::new();

    if path == RULE_FILE {
        return violations;
    }

    for (index, (line, code)) in source.lines().zip(code_only(source).lines()).enumerate() {
        let number = index + 1;
        let trimmed = code.trim_start();

        if code.contains("//") || code.contains("/*") {
            violations.push(format!(
                "{path}:{number}: comment found; rename or restructure instead"
            ));
        }
        if code.contains("#[allow") || code.contains("#![allow") || code.contains("#[expect(") {
            violations.push(format!(
                "{path}:{number}: a lint is switched off; fix the code instead"
            ));
        }

        for banned in BANNED_IMPORTS {
            if trimmed.starts_with(banned) {
                violations.push(format!(
                    "{path}:{number}: `{banned}` is banned; import gpui-kit items by name"
                ));
            }
        }

        if path != THEME_FILE {
            for call in RAW_COLOR_CALLS {
                if line.contains(call) {
                    violations.push(format!(
                        "{path}:{number}: raw color `{call}`; use a Palette token from theme.rs"
                    ));
                }
            }
        }
    }

    violations
}

fn code_only(source: &str) -> String {
    let mut code = String::with_capacity(source.len());
    let mut rest = source;

    while let Some(letter) = rest.chars().next() {
        let literal = match letter {
            '"' => quoted(rest),
            'r' if !ends_in_word(&code) => raw_string(rest),
            '\'' => character(rest),
            _ => None,
        };
        let length = literal.unwrap_or(letter.len_utf8());
        let (taken, following) = rest.split_at(length);
        if literal.is_some() {
            code.extend(taken.chars().filter(|letter| *letter == '\n'));
        } else {
            code.push_str(taken);
        }
        rest = following;
    }

    code
}

fn ends_in_word(code: &str) -> bool {
    code.ends_with(|letter: char| letter.is_alphanumeric() || letter == '_')
        && !code.ends_with(" b")
        && !code.ends_with("(b")
}

fn quoted(text: &str) -> Option<usize> {
    let mut escaped = false;
    for (index, letter) in text.char_indices().skip(1) {
        match letter {
            _ if escaped => escaped = false,
            '\\' => escaped = true,
            '"' => return Some(index + 1),
            _ => {}
        }
    }

    Some(text.len())
}

fn raw_string(text: &str) -> Option<usize> {
    let hashes = text
        .chars()
        .skip(1)
        .take_while(|letter| *letter == '#')
        .count();
    let opening = 1 + hashes;
    let inside = text.get(opening..)?.strip_prefix('"')?;
    let closing = format!("\"{}", "#".repeat(hashes));
    let end = inside.find(&closing)?;

    Some(opening + 1 + end + closing.len())
}

fn character(text: &str) -> Option<usize> {
    let mut letters = text.char_indices().skip(1);
    let (_, first) = letters.next()?;
    if first == '\\' {
        letters.next()?;
        return letters
            .find(|(_, letter)| *letter == '\'')
            .map(|(index, _)| index + 1);
    }

    letters
        .next()
        .filter(|(_, letter)| *letter == '\'')
        .map(|(index, _)| index + 1)
}

fn rust_files(folder: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    let Ok(entries) = fs::read_dir(folder) else {
        return files;
    };

    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            files.extend(rust_files(&path));
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            files.push(path);
        }
    }

    files
}

fn relative_path(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

#[cfg(test)]
mod tests {
    use super::{
        REQUIRED_LINTS, check_app_manifest, check_relay_manifest, check_source,
        check_workspace_lints, inherits_lints,
    };
    use std::path::Path;

    const VIEW: &str = "crates/app/src/shell.rs";

    const CLEAN_RELAY: &str = "[package]\nname = \"loregalia-relay\"\n\n[dependencies]\nloregalia-core.workspace = true\naxum = \"0.8\"\n";

    #[test]
    fn a_relay_using_only_core_passes() {
        assert!(check_relay_manifest(CLEAN_RELAY).is_empty());
    }

    #[test]
    fn a_relay_depending_on_gpui_is_rejected() {
        let manifest = format!("{CLEAN_RELAY}gpui-kit.workspace = true\n");

        let violations = check_relay_manifest(&manifest);

        assert_eq!(violations.len(), 1);
        assert!(violations[0].contains("gpui"));
    }

    #[test]
    fn a_relay_depending_on_the_app_crate_is_rejected() {
        let manifests = [
            format!("{CLEAN_RELAY}loregalia.workspace = true\n"),
            format!("{CLEAN_RELAY}loregalia = {{ path = \"../app\" }}\n"),
            format!("{CLEAN_RELAY}\n[dependencies.loregalia]\nworkspace = true\n"),
            format!("{CLEAN_RELAY}views = {{ package = \"loregalia\", version = \"0.1\" }}\n"),
            format!("{CLEAN_RELAY}views = {{ path = \"../../crates/app\" }}\n"),
        ];

        for manifest in manifests {
            let violations = check_relay_manifest(&manifest);

            assert_eq!(violations.len(), 1, "{manifest}");
            assert!(violations[0].contains("crates/app"), "{manifest}");
        }
    }

    #[test]
    fn a_missing_relay_crate_is_not_a_violation() {
        let mut violations = Vec::new();

        super::check_relay(Path::new("no-such-root"), &mut violations);

        assert!(violations.is_empty());
    }

    #[test]
    fn clean_source_passes() {
        let source = "use gpui_kit::div;\n\nfn view() {\n    div();\n}\n";

        assert!(check_source(VIEW, source).is_empty());
    }

    #[test]
    fn comments_are_reported_with_their_line() {
        let violations = check_source(VIEW, "fn a() {}\n// explain\n");

        assert_eq!(violations.len(), 1);
        assert!(violations[0].starts_with("crates/app/src/shell.rs:2:"));
    }

    #[test]
    fn comments_are_found_after_code_and_in_blocks_but_not_in_text() {
        for commented in [
            "let a = 1; // note\n",
            "let a = /* one */ 1;\n",
            "'\"'; // x\n",
        ] {
            assert_eq!(check_source(VIEW, commented).len(), 1, "{commented}");
        }
        for clean in [
            "let a = \"https://example.test\";\n",
            "let a = \"say \\\"hi\\\" // not a comment\";\n",
            "let a = r#\"a \" // b\"#;\n",
            "let a = br#\"{\"a\":\"//\"}\"#;\n",
            "let slash = '/'; let next = '/';\n",
            "fn a<'a>(b: &'a str) -> &'a str {\n",
            "let a = \"two\n// lines\";\n",
        ] {
            assert!(check_source(VIEW, clean).is_empty(), "{clean}");
        }
    }

    #[test]
    fn switching_a_lint_off_is_reported() {
        let off = format!("#[{}(clippy::unwrap_used)]\nfn a() {{}}\n", "allow");

        assert_eq!(check_source(VIEW, &off).len(), 1);
    }

    #[test]
    fn the_app_may_not_reach_for_sql_or_http() {
        assert!(check_app_manifest("loregalia-core.workspace = true\n").is_empty());
        assert_eq!(check_app_manifest("rusqlite.workspace = true\n").len(), 1);
        assert_eq!(check_app_manifest("ureq = \"3\"\n").len(), 1);
    }

    #[test]
    fn every_required_lint_must_stay_in_place() {
        let complete = REQUIRED_LINTS.join("\n");
        assert!(check_workspace_lints(&complete).is_empty());

        let weakened = complete.replace("unwrap_used = \"deny\"", "unwrap_used = \"allow\"");
        assert_eq!(check_workspace_lints(&weakened).len(), 1);
        assert!(inherits_lints("[lints]\nworkspace = true\n"));
        assert!(!inherits_lints("[dependencies]\nworkspace = true\n"));
    }

    #[test]
    fn wildcard_gpui_import_is_rejected() {
        assert_eq!(check_source(VIEW, "use gpui_kit::*;\n").len(), 1);
    }

    #[test]
    fn raw_colors_are_rejected_outside_the_theme() {
        assert_eq!(check_source(VIEW, "let c = rgb(0x111315);\n").len(), 1);
    }

    #[test]
    fn raw_colors_are_allowed_in_the_theme() {
        let source = "let c = rgb(0x111315);\n";

        assert!(check_source("crates/app/src/theme.rs", source).is_empty());
    }
}
