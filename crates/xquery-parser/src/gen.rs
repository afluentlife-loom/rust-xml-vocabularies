//! The generator (plan-0030 S1): xquery-grammar-31.json, the CL exporter's
//! grammar as data (plan-0027 S2, tools/emit-xquery-grammar.lisp), written
//! as the Rust table src/grammar31.rs.
//!
//! Nothing in the table is written by hand. Each production keeps its
//! number, name, id, right-hand side and notes; its term is the JSON term
//! `[op, …]` as a [`T`](super::peg::T) value, a nonterminal by its index in
//! the production order; a character class is compiled to its ranges here,
//! once, as peg.lisp's COMPILE-CHARCLASS compiles it at first use. The
//! catalogues beside the productions (the notes, A.3's reserved function
//! names, A.2.2's terminal classes, the overrides) are written as they
//! are, so the notes and the overrides are checked against the JSON and
//! not against a list anybody typed.
//!
//! Run by `cargo run -p xquery-parser --example gen-grammar`; tests/grammar.rs
//! regenerates the text and compares it with the committed file.

use crate::json::{self, Json};
use std::fmt::Write as _;

fn s<'a>(j: &'a Json, k: &str) -> Result<&'a str, String> {
    j.get(k).and_then(Json::as_str).ok_or_else(|| format!("{k} is not a string"))
}

fn arr<'a>(j: &'a Json, k: &str) -> Result<&'a [Json], String> {
    j.get(k).and_then(Json::as_arr).ok_or_else(|| format!("{k} is not an array"))
}

fn lit(text: &str) -> String {
    format!("{text:?}")
}

/// peg.lisp's COMPILE-CHARCLASS: `^` negates; `#xHHHH` or one character,
/// optionally `-` and another, is a range.
pub fn compile_class(source: &str) -> (bool, Vec<(char, char)>) {
    let cs: Vec<char> = source.chars().collect();
    let (mut i, n) = (0, cs.len());
    let mut negate = false;
    if n > 0 && cs[0] == '^' {
        negate = true;
        i = 1;
    }
    let one = |i: &mut usize| -> char {
        if cs[*i] == '#' && *i + 1 < n && (cs[*i + 1] == 'x' || cs[*i + 1] == 'X') {
            let start = *i + 2;
            let mut end = start;
            while end < n && cs[end].is_ascii_hexdigit() {
                end += 1;
            }
            let v = u32::from_str_radix(&cs[start..end].iter().collect::<String>(), 16).expect("hex");
            *i = end;
            char::from_u32(v).expect("a character")
        } else {
            *i += 1;
            cs[*i - 1]
        }
    };
    let mut ranges = Vec::new();
    while i < n {
        let lo = one(&mut i);
        if i < n && cs[i] == '-' && i + 1 < n {
            i += 1;
            ranges.push((lo, one(&mut i)));
        } else {
            ranges.push((lo, lo));
        }
    }
    (negate, ranges)
}

fn term(t: &Json, index: &dyn Fn(&str) -> Option<usize>, out: &mut String) -> Result<(), String> {
    let a = t.as_arr().ok_or("a term is not an array")?;
    let op = a.first().and_then(Json::as_str).ok_or("a term without an operator")?;
    let one = |out: &mut String| -> Result<(), String> {
        if a.len() != 2 {
            return Err(format!("{op} takes one term"));
        }
        out.push('&');
        term(&a[1], index, out)
    };
    match op {
        "lit" => {
            let _ = write!(out, "T::Lit({})", lit(a[1].as_str().ok_or("lit")?));
        }
        "class" => {
            let src = a[1].as_str().ok_or("class")?;
            let (negate, ranges) = compile_class(src);
            let _ = write!(out, "T::Class(&Class {{ source: {}, negate: {negate}, ranges: &[", lit(src));
            for (i, (lo, hi)) in ranges.iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                let _ = write!(out, "({lo:?}, {hi:?})");
            }
            out.push_str("] })");
        }
        "nt" => {
            let name = a[1].as_str().ok_or("nt")?;
            let i = index(name).ok_or_else(|| format!("undefined production {name}"))?;
            let unlinked = a.get(2).and_then(|o| o.get("unlinked")) == Some(&Json::Bool(true));
            let _ = write!(out, "T::Nt(p::{name}, {unlinked})");
            let _ = i;
        }
        "xml-nt" => {
            let _ = write!(out, "T::XmlNt(Xml::{})", a[1].as_str().ok_or("xml-nt")?);
        }
        "opt" | "star" | "plus" => {
            out.push_str(match op {
                "opt" => "T::Opt(",
                "star" => "T::Star(",
                _ => "T::Plus(",
            });
            one(out)?;
            out.push(')');
        }
        "seq" | "alt" => {
            out.push_str(if op == "seq" { "T::Seq(&[" } else { "T::Alt(&[" });
            for (i, sub) in a[1..].iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                term(sub, index, out)?;
            }
            out.push_str("])");
        }
        "diff" => {
            if a.len() != 3 {
                return Err("diff takes two terms".into());
            }
            out.push_str("T::Diff(&");
            term(&a[1], index, out)?;
            out.push_str(", &");
            term(&a[2], index, out)?;
            out.push(')');
        }
        other => return Err(format!("unknown grammar operator {other}")),
    }
    Ok(())
}

fn str_list(items: &[Json]) -> Result<String, String> {
    let mut out = String::from("&[");
    for (i, x) in items.iter().enumerate() {
        if i > 0 {
            out.push_str(", ");
        }
        out.push_str(&lit(x.as_str().ok_or("a list of strings")?));
    }
    out.push(']');
    Ok(out)
}

/// The Rust text of grammar31.rs for the grammar JSON TEXT.
///
/// The technique: spec:doc-rust-grammar#generated-grammar (implements) “The grammar is the specification's”.
pub fn generate(text: &str) -> Result<String, String> {
    let g = json::parse(text).map_err(|e| format!("not JSON: {e:?}"))?;
    if s(&g, "format")? != "xquery-grammar" {
        return Err("not an xquery-grammar file".into());
    }
    let prods = arr(&g, "productions")?;
    let names: Vec<&str> = prods.iter().map(|p| s(p, "name")).collect::<Result<_, _>>()?;
    let index = |n: &str| names.iter().position(|x| *x == n);
    let mut out = String::new();
    out.push_str("// GENERATED by `cargo run -p xquery-parser --example gen-grammar` from\n");
    let _ = writeln!(out, "// crates/xpath-ir/grammar/xquery-grammar-31.json ({}, {} productions,", s(&g, "grammar")?, prods.len());
    let _ = writeln!(out, "// written by the CL exporter from {}). Do not edit: regenerate.", s(&g, "source")?);
    out.push_str("// tests/grammar.rs compares this file with a fresh generation.\n\n");
    out.push_str("#![allow(non_upper_case_globals)]\n\n");
    out.push_str("use super::peg::{Class, Production, Xml, T};\n\n");
    let _ = writeln!(out, "pub const GRAMMAR: &str = {};", lit(s(&g, "grammar")?));
    let _ = writeln!(out, "pub const VERSION: u32 = {};\n", g.get("version").map(|v| v.to_text()).unwrap_or_default());
    out.push_str("/// Each production's index in [`PRODUCTIONS`], by its name.\npub mod p {\n");
    for (i, n) in names.iter().enumerate() {
        let _ = writeln!(out, "    pub const {n}: u16 = {i};");
    }
    out.push_str("}\n\n");
    let _ = writeln!(out, "pub static PRODUCTIONS: [Production; {}] = [", prods.len());
    for p in prods {
        let number = p.get("number").map(|v| v.to_text()).ok_or("number")?;
        let notes = match p.get("notes") {
            Some(Json::Arr(a)) => str_list(a)?,
            _ => "&[]".into(),
        };
        let lexical = p.get("lexical") == Some(&Json::Bool(true));
        let mut t = String::new();
        term(p.get("term").ok_or("term")?, &index, &mut t)?;
        let _ = writeln!(
            out,
            "    Production {{ number: {number}, name: {}, id: {}, lexical: {lexical}, notes: {notes},\n        rhs: {},\n        term: {t} }},",
            lit(s(p, "name")?),
            lit(s(p, "id")?),
            lit(s(p, "rhs")?)
        );
    }
    out.push_str("];\n\n");
    out.push_str("/// The REC's note catalogue: (anchor, label, how many productions it governs).\n");
    let notes = arr(&g, "notes")?;
    let _ = writeln!(out, "pub static NOTES: [(&str, &str, usize); {}] = [", notes.len());
    for n in notes {
        let _ = writeln!(out, "    ({}, {}, {}),", lit(s(n, "anchor")?), lit(s(n, "label")?), n.get("governs").map(|v| v.to_text()).ok_or("governs")?);
    }
    out.push_str("];\n\n");
    out.push_str("/// The CL implementation's notes: (anchor, the productions it governs).\n");
    let imps = arr(&g, "note-implementations")?;
    let _ = writeln!(out, "pub static NOTE_IMPLEMENTATIONS: [(&str, &[&str]); {}] = [", imps.len());
    for n in imps {
        let _ = writeln!(out, "    ({}, {}),", lit(s(n, "anchor")?), str_list(arr(n, "governs")?)?);
    }
    out.push_str("];\n\n");
    out.push_str("/// A.3 Reserved Function Names.\n");
    let r = arr(&g, "reserved-function-names")?;
    let _ = writeln!(out, "pub static RESERVED_FUNCTION_NAMES: [&str; {}] = {};\n", r.len(), &str_list(r)?[1..]);
    out.push_str("/// The productions a port matches by hand, as notes.lisp does.\n");
    let o = arr(&g, "overrides")?;
    let _ = writeln!(out, "pub static OVERRIDES: [&str; {}] = {};\n", o.len(), &str_list(o)?[1..]);
    for c in arr(&g, "terminal-classes")? {
        let class = s(c, "class")?;
        let members = arr(c, "members")?;
        let const_name = class.to_uppercase().replace('-', "_");
        let _ = writeln!(out, "/// A.2.2's {class} terminal symbols: (is a nonterminal, the name or the literal).");
        let _ = writeln!(out, "pub static {const_name}: [(bool, &str); {}] = [", members.len());
        for m in members {
            let m = m.as_arr().ok_or("a member")?;
            let _ = writeln!(out, "    ({}, {}),", m[0].as_str() == Some("nt"), lit(m[1].as_str().ok_or("member")?));
        }
        out.push_str("];\n\n");
    }
    Ok(out)
}

/// The Rust text of grammar40.rs (cl plan-0353): the XQuery 4.0 draft's
/// grammar JSON TEXT40, keyed against the 3.1 grammar JSON TEXT31 so that
/// ONE KEY NAMES ONE PRODUCTION NAME in both tables — a name 3.1 defines
/// its grammar31.rs index, a name only the draft defines a key after them,
/// in the draft's order. Its `p' module holds every name of either grammar,
/// so `grammar40::p::X == grammar31::p::X' for every 3.1 name and an action
/// keyed on it reads a node of either table; its terms name nonterminals by
/// key. The reader composes the two (peg.lisp BASE-PRODUCTION) at match
/// time; nothing here chooses between them.
pub fn generate_40(text40: &str, text31: &str) -> Result<String, String> {
    let g = json::parse(text40).map_err(|e| format!("not JSON: {e:?}"))?;
    let g31 = json::parse(text31).map_err(|e| format!("not JSON: {e:?}"))?;
    if s(&g, "format")? != "xquery-grammar" || s(&g31, "format")? != "xquery-grammar" {
        return Err("not an xquery-grammar file".into());
    }
    let prods = arr(&g, "productions")?;
    let names: Vec<&str> = prods.iter().map(|p| s(p, "name")).collect::<Result<_, _>>()?;
    let names31: Vec<&str> = arr(&g31, "productions")?.iter().map(|p| s(p, "name")).collect::<Result<_, _>>()?;
    let mut keys: Vec<&str> = names31.clone();
    keys.extend(names.iter().filter(|n| !names31.contains(n)));
    let key = |n: &str| keys.iter().position(|x| *x == n);
    let mut out = String::new();
    out.push_str("// GENERATED by `cargo run -p xquery-parser --example gen-grammar` from\n");
    let _ = writeln!(out, "// crates/xquery-parser/grammar/xquery-grammar-40.json ({}, {} productions,", s(&g, "grammar")?, prods.len());
    let _ = writeln!(out, "// written by the CL exporter from {}), keyed against", s(&g, "source")?);
    let _ = writeln!(out, "// xquery-grammar-31.json ({} productions). Do not edit: regenerate.", names31.len());
    out.push_str("// tests/grammar.rs compares this file with a fresh generation.\n\n");
    out.push_str("#![allow(non_upper_case_globals)]\n\n");
    out.push_str("use super::peg::{Class, Production, Xml, T};\n\n");
    let _ = writeln!(out, "pub const GRAMMAR: &str = {};", lit(s(&g, "grammar")?));
    let _ = writeln!(out, "pub const VERSION: u32 = {};\n", g.get("version").map(|v| v.to_text()).unwrap_or_default());
    out.push_str("/// The keys of both grammars' names: a 3.1 name's index in\n/// grammar31.rs, then the names only the draft defines.\n");
    let _ = writeln!(out, "pub const KEY_COUNT: usize = {};\n", keys.len());
    let _ = writeln!(out, "/// The first key of a name only the draft defines.\npub const FIRST_DRAFT_KEY: u16 = {};\n", names31.len());
    out.push_str("/// Each name's key, by its name: every name of either grammar.\npub mod p {\n");
    for (i, n) in keys.iter().enumerate() {
        let _ = writeln!(out, "    pub const {n}: u16 = {i};");
    }
    out.push_str("}\n\n");
    out.push_str("/// Each key's name.\n");
    let _ = writeln!(out, "pub static KEY_NAMES: [&str; {}] = {};\n", keys.len(), &str_list(&keys.iter().map(|k| Json::Str(k.to_string())).collect::<Vec<_>>())?[1..]);
    out.push_str("/// The key of each production of [`PRODUCTIONS`].\n");
    let _ = writeln!(out, "pub static KEYS: [u16; {}] = [", prods.len());
    for n in &names {
        let _ = writeln!(out, "    p::{n},");
    }
    out.push_str("];\n\n");
    let _ = writeln!(out, "/// The draft's productions, in its order; a nonterminal by its key.\npub static PRODUCTIONS: [Production; {}] = [", prods.len());
    for p in prods {
        let number = p.get("number").map(|v| v.to_text()).ok_or("number")?;
        let notes = match p.get("notes") {
            Some(Json::Arr(a)) => str_list(a)?,
            _ => "&[]".into(),
        };
        let lexical = p.get("lexical") == Some(&Json::Bool(true));
        let mut t = String::new();
        term(p.get("term").ok_or("term")?, &key, &mut t)?;
        let _ = writeln!(
            out,
            "    Production {{ number: {number}, name: {}, id: {}, lexical: {lexical}, notes: {notes},\n        rhs: {},\n        term: {t} }},",
            lit(s(p, "name")?),
            lit(s(p, "id")?),
            lit(s(p, "rhs")?)
        );
    }
    out.push_str("];\n\n");
    out.push_str("/// The names whose draft production the reader reads under 4.0\n/// (actions.lisp ADOPT-40-PRODUCTIONS).\n");
    let a = arr(&g, "adopted")?;
    let _ = writeln!(out, "pub static ADOPTED: [&str; {}] = {};\n", a.len(), &str_list(a)?[1..]);
    out.push_str("/// A.4 Reserved Function Names.\n");
    let r = arr(&g, "reserved-function-names")?;
    let _ = writeln!(out, "pub static RESERVED_FUNCTION_NAMES: [&str; {}] = {};\n", r.len(), &str_list(r)?[1..]);
    out.push_str("/// A.1.2 Constraint: unreserved-name's keywords.\n");
    let u = arr(&g, "unreserved-name-keywords")?;
    let _ = writeln!(out, "pub static UNRESERVED_NAME_KEYWORDS: [&str; {}] = {};\n", u.len(), &str_list(u)?[1..]);
    out.push_str("/// The productions a port matches by hand, as notes.lisp does.\n");
    let o = arr(&g, "overrides")?;
    let _ = writeln!(out, "pub static OVERRIDES: [&str; {}] = {};", o.len(), &str_list(o)?[1..]);
    Ok(out)
}

/// The Rust text of grammar_xpath40.rs (cl plan-0360): the XPath mode's
/// 4.0 table — the XPath 3.1 REC's grammar JSON TEXTXP31 and the XPath 4.0
/// draft's TEXTXP40 (the CL reader's grammar-xpath-31 and grammar-xpath-40),
/// keyed in ONE key space with grammar40.rs's (from TEXT31 and TEXT40, as
/// [`generate_40`] keys it), so ONE KEY NAMES ONE PRODUCTION NAME in every
/// table: a name either XQuery table knows its key there, a name only XPath
/// knows a key after them, in the XPath 3.1 REC's order and then the
/// draft's. Its `p' module is grammar40's and those names; its terms name
/// nonterminals by key. The reader composes the two XPath tables (peg.lisp
/// BASE-PRODUCTION under *GRAMMAR* :XPATH-31) at match time; nothing here
/// chooses between them.
pub fn generate_xpath_40(textxp31: &str, textxp40: &str, text31: &str, text40: &str) -> Result<String, String> {
    let parse = |t: &str| json::parse(t).map_err(|e| format!("not JSON: {e:?}"));
    let (xp31, xp40, g31, g40) = (parse(textxp31)?, parse(textxp40)?, parse(text31)?, parse(text40)?);
    for g in [&xp31, &xp40, &g31, &g40] {
        if s(g, "format")? != "xquery-grammar" {
            return Err("not an xquery-grammar file".into());
        }
    }
    let names_of = |g: &Json| -> Result<Vec<String>, String> { arr(g, "productions")?.iter().map(|p| s(p, "name").map(str::to_string)).collect() };
    let mut keys: Vec<String> = names_of(&g31)?;
    for n in names_of(&g40)? {
        if !keys.contains(&n) {
            keys.push(n);
        }
    }
    let first_xpath_key = keys.len();
    for n in names_of(&xp31)?.into_iter().chain(names_of(&xp40)?) {
        if !keys.contains(&n) {
            keys.push(n);
        }
    }
    let key = |n: &str| keys.iter().position(|x| x == n);
    let mut out = String::new();
    out.push_str("// GENERATED by `cargo run -p xquery-parser --example gen-grammar` from\n");
    let _ = writeln!(out, "// crates/xquery-parser/grammar/xquery-grammar-xpath-31.json ({}, {} productions)", s(&xp31, "grammar")?, arr(&xp31, "productions")?.len());
    let _ = writeln!(out, "// and xquery-grammar-xpath-40.json ({}, {} productions), written by the CL", s(&xp40, "grammar")?, arr(&xp40, "productions")?.len());
    let _ = writeln!(out, "// exporter from {} and {}, keyed against", s(&xp31, "source")?, s(&xp40, "source")?);
    out.push_str("// grammar40.rs's keys. Do not edit: regenerate.\n");
    out.push_str("// tests/grammar.rs compares this file with a fresh generation.\n\n");
    out.push_str("#![allow(non_upper_case_globals)]\n\n");
    out.push_str("use super::peg::{Class, Production, Xml, T};\n\n");
    let _ = writeln!(out, "pub const GRAMMAR: &str = {};", lit(s(&xp40, "grammar")?));
    let _ = writeln!(out, "pub const VERSION: u32 = {};\n", xp40.get("version").map(|v| v.to_text()).unwrap_or_default());
    out.push_str("/// The keys of every grammar's names: grammar40.rs's, then the names\n/// only XPath defines.\n");
    let _ = writeln!(out, "pub const KEY_COUNT: usize = {};\n", keys.len());
    let _ = writeln!(out, "/// The first key of a name only XPath defines.\npub const FIRST_XPATH_KEY: u16 = {first_xpath_key};\n");
    out.push_str("/// Each name's key, by its name: grammar40's and the XPath names.\npub mod p {\n    pub use super::super::grammar40::p::*;\n");
    for (i, n) in keys.iter().enumerate().skip(first_xpath_key) {
        let _ = writeln!(out, "    pub const {n}: u16 = {i};");
    }
    out.push_str("}\n\n");
    out.push_str("/// Each key's name.\n");
    let _ = writeln!(out, "pub static KEY_NAMES: [&str; {}] = {};\n", keys.len(), &str_list(&keys.iter().map(|k| Json::Str(k.clone())).collect::<Vec<_>>())?[1..]);
    for (g, which, what) in [(&xp31, "31", "The XPath 3.1 REC's"), (&xp40, "40", "The XPath 4.0 draft's")] {
        let prods = arr(g, "productions")?;
        let _ = writeln!(out, "/// The key of each production of [`PRODUCTIONS_{which}`].");
        let _ = writeln!(out, "pub static KEYS_{which}: [u16; {}] = [", prods.len());
        for p in prods {
            let _ = writeln!(out, "    p::{},", s(p, "name")?);
        }
        out.push_str("];\n\n");
        let _ = writeln!(out, "/// {what} productions, in its order; a nonterminal by its key.\npub static PRODUCTIONS_{which}: [Production; {}] = [", prods.len());
        for p in prods {
            let number = p.get("number").map(|v| v.to_text()).ok_or("number")?;
            let notes = match p.get("notes") {
                Some(Json::Arr(a)) => str_list(a)?,
                _ => "&[]".into(),
            };
            let lexical = p.get("lexical") == Some(&Json::Bool(true));
            let mut t = String::new();
            term(p.get("term").ok_or("term")?, &key, &mut t)?;
            let _ = writeln!(
                out,
                "    Production {{ number: {number}, name: {}, id: {}, lexical: {lexical}, notes: {notes},\n        rhs: {},\n        term: {t} }},",
                lit(s(p, "name")?),
                lit(s(p, "id")?),
                lit(s(p, "rhs")?)
            );
        }
        out.push_str("];\n\n");
    }
    out.push_str("/// The names whose XPath 4.0 production the XPath mode reads under 4.0:\n/// the XQuery reader's (actions.lisp ADOPT-40-PRODUCTIONS) the draft defines.\n");
    let a = arr(&xp40, "adopted")?;
    let _ = writeln!(out, "pub static ADOPTED: [&str; {}] = {};\n", a.len(), &str_list(a)?[1..]);
    out.push_str("/// …and the XPath mode's own (ADOPT-XPATH-40-PRODUCTIONS).\n");
    let a = arr(&xp40, "adopted-xpath")?;
    let _ = writeln!(out, "pub static ADOPTED_XPATH: [&str; {}] = {};\n", a.len(), &str_list(a)?[1..]);
    out.push_str("/// The XPath 4.0 draft's A.4 Reserved Function Names.\n");
    let r = arr(&xp40, "reserved-function-names")?;
    let _ = writeln!(out, "pub static RESERVED_FUNCTION_NAMES: [&str; {}] = {};", r.len(), &str_list(r)?[1..]);
    Ok(out)
}

/// cl plan-0490 (cl plan-0489 F2): the XQuery grammar file BASE with the
/// grammar extension EXT merged into it, as a grammar file [`generate`] and
/// [`generate_40`] read. EXT is xquery-update-grammar.json (format
/// `xquery-grammar-extension', the CL engine's src/xquery-update/grammar.lisp
/// written by tools/emit-xquery-grammar.lisp EMIT-XQUF): its
/// `derived-GRAMMAR' member holds the productions its deltas derive over
/// the base GRAMMAR names (ExprSingle, Setter, AnnotatedDecl, CastExpr and
/// the inserted level TransformWithExpr), so the merge applies no delta
/// itself and is held to the reader's derivation. Each derived production
/// stands in place of the base's production with its id (the base's notes
/// and ws:explicit kept); one with the extension's id is appended; one with
/// another grammar's id is that grammar's, not this one's (under 4.0 an
/// unadopted name is read from 3.1: [`super::peg::production_40`]). With
/// PRODUCTIONS, EXT's own productions follow; a base with an `adopted' list
/// adopts each production appended, so its reading is this base's. The
/// merge refuses a derived production it cannot place.
pub fn merge_extension(base: &str, ext: &str, productions: bool) -> Result<String, String> {
    let g = json::parse(base).map_err(|e| format!("not JSON: {e:?}"))?;
    let x = json::parse(ext).map_err(|e| format!("not JSON: {e:?}"))?;
    if s(&g, "format")? != "xquery-grammar" {
        return Err("not an xquery-grammar file".into());
    }
    if s(&x, "format")? != "xquery-grammar-extension" || x.get("version").map(Json::to_text).as_deref() != Some("1") {
        return Err("not an xquery-grammar-extension file, version 1".into());
    }
    let key = s(&g, "grammar")?;
    let own = format!("{}-", s(&x, "extension")?);
    let derived = arr(&x, &format!("derived-{key}"))?;
    let Json::Obj(members) = g.clone() else { return Err("a grammar that is not an object".into()) };
    let mut prods: Vec<Json> = arr(&g, "productions")?.to_vec();
    let mut adopted: Vec<Json> = Vec::new();
    for d in derived {
        let id = s(d, "id")?;
        if let Some(i) = prods.iter().position(|p| p.get("id").and_then(Json::as_str) == Some(id)) {
            let Json::Obj(mut dm) = d.clone() else { return Err(format!("derived {id} is not an object")) };
            for k in ["notes", "lexical"] {
                if let Some(v) = prods[i].get(k) {
                    dm.insert(dm.iter().position(|(m, _)| m == "rhs").unwrap_or(dm.len()), (k.into(), v.clone()));
                }
            }
            prods[i] = Json::Obj(dm);
        } else if id.starts_with(&own) {
            prods.push(d.clone());
            adopted.push(Json::Str(s(d, "name")?.into()));
        } else if id.starts_with("prod-") && !id.starts_with(&format!("prod-{}", key.replace('-', ""))) {
            // another grammar's production, derived for the reading under this one
        } else {
            return Err(format!("derived {id}: no production of {key} has its id"));
        }
    }
    if productions {
        prods.extend(arr(&x, "productions")?.iter().cloned());
    }
    let source = format!("{}, with {} ({})", s(&g, "source")?, s(&x, "source")?, s(&x, "extension")?);
    let merged = members
        .into_iter()
        .map(|(k, v)| match k.as_str() {
            "source" => (k, Json::Str(source.clone())),
            "productions" => (k, Json::Arr(prods.clone())),
            "adopted" => {
                let Json::Arr(mut a) = v else { return (k, v) };
                a.extend(adopted.iter().cloned());
                (k, Json::Arr(a))
            }
            _ => (k, v),
        })
        .collect();
    Ok(Json::Obj(merged).to_text())
}

/// The inverse of the generator's term writer: a generated term as the
/// JSON term it came from (the round trip, plan-0030 S1); a nonterminal of
/// any table named by its key ([`super::grammar_xpath40::KEY_NAMES`]).
pub fn term_json(t: &super::peg::T) -> Json {
    use super::grammar_xpath40::KEY_NAMES;
    use super::peg::{Xml, T};
    let op = |o: &str, mut rest: Vec<Json>| {
        let mut v = vec![Json::Str(o.into())];
        v.append(&mut rest);
        Json::Arr(v)
    };
    match t {
        T::Lit(s) => op("lit", vec![Json::Str(s.to_string())]),
        T::Class(c) => op("class", vec![Json::Str(c.source.to_string())]),
        T::Nt(i, unlinked) => {
            let mut v = vec![Json::Str(KEY_NAMES[*i as usize].into())];
            if *unlinked {
                v.push(Json::Obj(vec![("unlinked".into(), Json::Bool(true))]));
            }
            op("nt", v)
        }
        T::XmlNt(x) => op(
            "xml-nt",
            vec![Json::Str(
                match x {
                    Xml::Char => "Char",
                    Xml::S => "S",
                    Xml::NCName => "NCName",
                    Xml::QName => "QName",
                    Xml::PITarget => "PITarget",
                    Xml::CharRef => "CharRef",
                }
                .into(),
            )],
        ),
        T::Opt(x) => op("opt", vec![term_json(x)]),
        T::Star(x) => op("star", vec![term_json(x)]),
        T::Plus(x) => op("plus", vec![term_json(x)]),
        T::Seq(xs) => op("seq", xs.iter().map(term_json).collect()),
        T::Alt(xs) => op("alt", xs.iter().map(term_json).collect()),
        T::Diff(a, b) => op("diff", vec![term_json(a), term_json(b)]),
    }
}
