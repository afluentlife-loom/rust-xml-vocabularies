//! The cell files under tests/data, read at compile time (include_str!), so
//! the tests need no file system on wasm32-wasip1.
#![allow(dead_code)] // each test target uses some of them

/// TSV-FIELD's inverse (the CL generator's escaping: \\ \t \n \r).
pub fn unfield(field: &str) -> String {
    let mut out = String::new();
    let mut chars = field.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('\\') => out.push('\\'),
                Some('t') => out.push('\t'),
                Some('n') => out.push('\n'),
                Some('r') => out.push('\r'),
                other => panic!("a bad escape \\{other:?} in {field:?}"),
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// TEXT's data lines (not `#' comments, not empty), each split at tabs
/// and unescaped.
pub fn rows(text: &str) -> Vec<Vec<String>> {
    text.lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
        .map(|l| l.split('\t').map(unfield).collect())
        .collect()
}

pub const PATH_CELLS: &str = include_str!("../data/path-cells.tsv");
pub const PATH_ORACLE: &str = include_str!("../data/path-oracle.tsv");
pub const SPEC_EXAMPLES: &str = include_str!("../data/spec-examples.tsv");
