//! plan-0070 S2: every JSON file of a CL export against THE HEADER LAYOUT
//! RULE (export::join_members, cl plan-0067), byte for byte:
//!
//!   cargo run --release -p weft-xpath-ir --example round_trip -- EXPORT-DIR-OR-FILE...
//!
//! Each file is split into its top-level members by the rule and joined
//! again, and each member's value must parse to the whole file's value for
//! that key; a file Export reads (the qt3-ir-cases and qt3-xquery-cases
//! formats) is also parsed and re-encoded whole by Export::encode. One line
//! per file; exit status 1 if any file fails.
use std::path::PathBuf;
use weft_xpath_ir::export::{join_members, split_members, Export};
use weft_xpath_ir::json::{self, Json};

fn check(text: &str) -> Result<String, String> {
    let members = split_members(text)?;
    if join_members(&members) != text {
        return Err("split and joined, the bytes differ".into());
    }
    let Ok(Json::Obj(whole)) = json::parse(text) else { return Err("not a JSON object".into()) };
    if whole.len() != members.len() {
        return Err(format!("{} members by the rule, {} by the parser", members.len(), whole.len()));
    }
    for (m, (k, v)) in members.iter().zip(&whole) {
        match json::parse(&format!("{{{m}}}")) {
            Ok(Json::Obj(one)) if one.len() == 1 && one[0].0 == *k && one[0].1 == *v => {}
            _ => return Err(format!("member {k:?} does not parse to the file's value")),
        }
    }
    let export = match Export::parse(text) {
        Ok(e) if e.version > 1 => e,
        _ => return Ok(format!("{} members by the rule", members.len())),
    };
    if export.encode(&export.cases) != text {
        return Err(format!("Export (version {}) re-encodes differently", export.version));
    }
    Ok(format!("{} members by the rule; Export version {}, {} cases, re-encoded byte for byte", members.len(), export.version, export.cases.len()))
}

fn main() {
    let mut files: Vec<PathBuf> = Vec::new();
    for a in std::env::args().skip(1) {
        let p = PathBuf::from(a);
        if p.is_dir() {
            let mut fs: Vec<PathBuf> = std::fs::read_dir(&p).expect("the directory").filter_map(|e| e.ok()).map(|e| e.path()).filter(|f| f.extension().is_some_and(|x| x == "json")).collect();
            fs.sort();
            files.extend(fs);
        } else {
            files.push(p);
        }
    }
    let mut failed = 0;
    for f in &files {
        let text = std::fs::read_to_string(f).unwrap_or_else(|e| panic!("{}: {e}", f.display()));
        match check(&text) {
            Ok(m) => println!("ok    {} ({} B): {m}", f.display(), text.len()),
            Err(m) => {
                failed += 1;
                println!("FAIL  {} ({} B): {m}", f.display(), text.len());
            }
        }
    }
    println!("{} files, {} round-trip, {failed} fail", files.len(), files.len() - failed);
    std::process::exit(i32::from(failed > 0));
}
