//! README.md and docs/ held to the repository (cl plan-0710): the README's
//! shape, every relative link and heading anchor, the Rust examples the
//! pages quote, and every file and identifier docs/techniques/ says holds a
//! technique. The README's numbers are tools/readme-numbers.py's, checked by
//! tools/green.sh. Each judge is proved on a planted text first.
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap()
}

fn text(path: &str) -> String {
    std::fs::read_to_string(root().join(path)).unwrap_or_else(|e| panic!("{path}: {e}"))
}

fn pages(dir: &str) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(root().join(dir))
        .unwrap()
        .map(|e| format!("{dir}/{}", e.unwrap().file_name().into_string().unwrap()))
        .filter(|p| p.ends_with(".md"))
        .collect();
    v.sort();
    v
}

/// TEXT's lines outside its fenced code blocks.
fn prose(text: &str) -> Vec<&str> {
    let mut fenced = false;
    text.lines()
        .filter(|l| {
            let fence = l.trim_start().starts_with("```");
            fenced ^= fence;
            !fence && !fenced
        })
        .collect()
}

/// GitHub's anchor for a heading: lower case, punctuation dropped, spaces
/// to hyphens.
fn slug(heading: &str) -> String {
    heading.to_lowercase().chars().filter(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_')).map(|c| if c == ' ' { '-' } else { c }).collect()
}

fn ids(text: &str) -> Vec<String> {
    prose(text).iter().filter_map(|l| l.strip_prefix("<a id=\"")?.strip_suffix("\"></a>")).map(str::to_string).collect()
}

fn anchors(text: &str) -> HashSet<String> {
    let headings = prose(text).into_iter().filter(|l| l.starts_with('#')).map(|l| slug(l.trim_start_matches('#').trim()));
    headings.chain(ids(text)).collect()
}

/// Directories tools/fresh-snapshot.exclude leaves out of what is published.
fn unpublished() -> Vec<String> {
    text("tools/fresh-snapshot.exclude").lines().filter(|l| !l.starts_with(['#', '!'])).filter_map(|l| l.split('\t').next()).filter(|p| !p.is_empty()).map(str::to_string).collect()
}

/// What is wrong with the relative links of TEXT, a page at PATH.
fn link_problems(path: &str, text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let hidden = unpublished();
    for line in prose(text) {
        for part in line.split("](").skip(1) {
            let link = part.split(')').next().unwrap();
            if link.contains("://") {
                continue;
            }
            let (file, anchor) = link.split_once('#').unwrap_or((link, ""));
            let target = if file.is_empty() { root().join(path) } else { root().join(path).parent().unwrap().join(file) };
            let Ok(target) = target.canonicalize() else {
                out.push(format!("{path}: {link}: no such file"));
                continue;
            };
            let Ok(inside) = target.strip_prefix(root()) else {
                out.push(format!("{path}: {link}: outside the repository"));
                continue;
            };
            let inside = inside.to_str().unwrap();
            if hidden.iter().any(|h| inside.starts_with(h.trim_end_matches('/'))) {
                out.push(format!("{path}: {link}: not published"));
            }
            let there = if file.is_empty() { Some(text.to_string()) } else { std::fs::read_to_string(&target).ok() };
            if !anchor.is_empty() && !there.is_some_and(|t| anchors(&t).contains(anchor)) {
                out.push(format!("{path}: {link}: no such heading or id"));
            }
        }
    }
    out
}

#[test]
fn every_relative_link_resolves_in_what_is_published() {
    let bad = link_problems("README.md", "[a](no/such.md) [b](#nowhere) [c](docs/investigations/) [d](LICENSE) [e](https://x.example/)");
    assert_eq!(bad.len(), 3, "{bad:?}");
    let mut all = vec!["README.md".to_string(), "CONTRIBUTING.md".to_string()];
    all.extend(pages("docs"));
    all.extend(pages("docs/techniques"));
    let bad: Vec<String> = all.iter().flat_map(|p| link_problems(p, &text(p))).collect();
    assert!(bad.is_empty(), "{bad:#?}");
}

fn shape_problems(readme: &str, description: &str) -> Vec<String> {
    let mut out = Vec::new();
    let lines: Vec<&str> = readme.lines().collect();
    if !lines[0].starts_with("# weft") {
        out.push("the title".into());
    }
    if lines.iter().skip(1).find(|l| !l.is_empty()) != Some(&description) || description.len() >= 120 {
        out.push("the description is not weft-xml's, under 120 characters".into());
    }
    let first = lines[..lines.len().min(36)].join("\n");
    for want in ["MIT", "git clone ", "cargo install "] {
        if !first.contains(want) {
            out.push(format!("{want} is not in the first screen"));
        }
    }
    let heads: Vec<&str> = prose(readme).into_iter().filter_map(|l| l.strip_prefix("## ")).collect();
    let at: Vec<Option<usize>> = ["Background", "Install", "Usage", "How it is made", "Not supported", "Contributing", "License"].iter().map(|w| heads.iter().position(|h| h == w)).collect();
    if at.contains(&None) || at.windows(2).any(|w| w[0] >= w[1]) || heads.last() != Some(&"License") {
        out.push(format!("the sections and their order: {heads:?}"));
    }
    out
}

#[test]
fn the_readme_keeps_its_shape() {
    let good = "# weft\n\nD\n\nMIT\ngit clone x\ncargo install y\n## Background\n## Install\n## Usage\n## How it is made\n## Not supported\n## Contributing\n## License\n";
    assert!(shape_problems(good, "D").is_empty());
    assert_eq!(shape_problems(good, "E").len(), 1);
    assert_eq!(shape_problems(&good.replace("## Contributing\n## License\n", "## License\n## Contributing\n"), "D").len(), 1);
    assert_eq!(shape_problems(&good.replace("MIT\n", ""), "D").len(), 1);
    let bad = shape_problems(&text("README.md"), env!("CARGO_PKG_DESCRIPTION"));
    assert!(bad.is_empty(), "{bad:#?}");
}

/// PAGE's Nth ```rust block, from 1.
fn rust_block(page: &str, n: usize) -> String {
    let t = text(page);
    let b = t.split("```rust\n").nth(n).unwrap_or_else(|| panic!("{page}: no rust block {n}"));
    b.split("```").next().unwrap().to_string()
}

#[test]
fn the_quoted_examples_are_the_files_cargo_builds() {
    for (page, n, file) in [("README.md", 1, "crates/xml/examples/transform.rs"), ("docs/usage.md", 1, "crates/xml/examples/query.rs"), ("docs/usage.md", 2, "crates/xml/examples/compile_once.rs")] {
        let f = text(file);
        let body = &f[f.find("\nuse ").unwrap() + 1..];
        assert_eq!(rust_block(page, n), body, "{page} and {file} differ");
    }
}

/// Whether WORD is in TEXT as a whole identifier.
fn names(text: &str, word: &str) -> bool {
    let part = |c: char| c.is_alphanumeric() || c == '_';
    text.match_indices(word).any(|(i, _)| !text[..i].ends_with(part) && !text[i + word.len()..].starts_with(part))
}

/// What is wrong with a technique page: an id used twice or missing from a
/// level-two heading, a section without its three parts, a file or an
/// identifier that does not exist.
fn technique_problems(path: &str, page: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen = HashMap::new();
    for id in ids(page) {
        if seen.insert(id.clone(), ()).is_some() {
            out.push(format!("{path}#{id}: the id is used twice"));
        }
    }
    let lines = prose(page);
    for (i, l) in lines.iter().enumerate() {
        if l.starts_with("## ") && !(i > 0 && lines[i - 1].starts_with("<a id=\"")) {
            out.push(format!("{path}: {l}: no id above it"));
        }
    }
    for section in lines.join("\n").split("\n<a id=\"").skip(1) {
        let id = section.split('"').next().unwrap();
        for part in ["\n### Prior art\n", "\n### Where it is\n", "\n### Measured\n"] {
            if !section.contains(part) {
                out.push(format!("{path}#{id}: no {}", part.trim()));
            }
        }
        let place = section.split("\n### Where it is\n").nth(1).unwrap_or("").split("\n### ").next().unwrap();
        let mut rows = 0;
        for row in place.lines().filter(|l| l.starts_with("- `")) {
            rows += 1;
            let mut ticks = row.split('`').skip(1).step_by(2);
            let file = ticks.next().unwrap();
            match std::fs::read_to_string(root().join(file)) {
                Err(_) => out.push(format!("{path}#{id}: no file {file}")),
                Ok(code) => out.extend(ticks.filter(|w| !names(&code, w)).map(|w| format!("{path}#{id}: {file} does not name {w}"))),
            }
        }
        if rows == 0 {
            out.push(format!("{path}#{id}: names no file"));
        }
    }
    out
}

#[test]
fn every_technique_names_code_that_exists() {
    let good = "# T\n\n<a id=\"a\"></a>\n## A\n\n### Prior art\n\nx\n\n### Where it is\n\n- `crates/xml/src/main.rs`: `main`\n\n### Measured\n\nx\n";
    assert!(technique_problems("p", good).is_empty());
    for (from, to) in [("`main`", "`no_such_name`"), ("main.rs", "gone.rs"), ("### Measured", "### Other"), ("<a id=\"a\"></a>\n## A", "<a id=\"a\"></a>\n\n## A")] {
        assert_eq!(technique_problems("p", &good.replace(from, to)).len(), 1, "{from} to {to}");
    }
    assert_eq!(technique_problems("p", &format!("{good}\n{}", good.trim_start_matches("# T\n\n"))).len(), 1, "an id twice");
    let mut sections = 0;
    let mut bad = Vec::new();
    for p in pages("docs/techniques").iter().filter(|p| !p.ends_with("/README.md")) {
        let t = text(p);
        sections += ids(&t).len();
        bad.extend(technique_problems(p, &t));
        assert!(text("docs/techniques/README.md").contains(&format!("]({})", p.rsplit('/').next().unwrap())), "{p}: not in the index");
    }
    assert!(sections >= 19, "{sections} sections");
    assert!(bad.is_empty(), "{bad:#?}");
}

/// The scheme of a citation, kept apart from what follows it: this file's
/// planted citations are not the port's (tools/citations.sh reads it too).
const SPEC: &str = "spec";

/// What is wrong between a techniques page and the code it describes, with
/// CODE the text of a file of the port (cl plan-0716): every section cited,
/// by the key doc-rust-PAGE, the id and the heading, from a file its `Where it
/// is' names.
fn citation_problems(path: &str, page: &str, code: impl Fn(&str) -> String) -> Vec<String> {
    let name = path.rsplit('/').next().unwrap().trim_end_matches(".md");
    let mut out = Vec::new();
    for section in prose(page).join("\n").split("\n<a id=\"").skip(1) {
        let id = section.split('"').next().unwrap();
        let heading = section.lines().nth(1).unwrap_or("").trim_start_matches('#').trim();
        let cited = format!("{SPEC}:doc-rust-{name}#{id} (implements) “{heading}”");
        let place = section.split("\n### Where it is\n").nth(1).unwrap_or("").split("\n### ").next().unwrap();
        let files: Vec<&str> = place.lines().filter_map(|l| l.strip_prefix("- `")).filter_map(|l| l.split('`').next()).collect();
        if !files.iter().any(|f| code(f).contains(&cited)) {
            out.push(format!("{path}#{id}: none of its files has {cited}"));
        }
    }
    out
}

#[test]
fn every_technique_is_cited_by_its_code() {
    let page = "# T\n\n<a id=\"a\"></a>\n## A b\n\n### Where it is\n\n- `x.rs`: `f`\n";
    assert!(citation_problems("docs/p.md", page, |_| format!("/// {SPEC}:doc-rust-p#a (implements) “A b”.")).is_empty());
    for code in ["", "doc-rust-p#a (implements) “A c”.", "doc-rust-p#b (implements) “A b”."] {
        assert_eq!(citation_problems("docs/p.md", page, |_| format!("/// {SPEC}:{code}")).len(), 1, "{code}");
    }
    let code = |f: &str| std::fs::read_to_string(root().join(f)).unwrap_or_default();
    let bad: Vec<String> = pages("docs/techniques").iter().filter(|p| !p.ends_with("/README.md")).flat_map(|p| citation_problems(p, &text(p), code)).collect();
    assert!(bad.is_empty(), "{bad:#?}");
}
