//! The update export's oracle runs' shared reading (cl plan-0517, cl
//! plan-0534): each row the run selects run through the XQuery runner with
//! its lists traced, and one line per row — its verdict beside CL's, its
//! lists and after-documents against `updates' and `after' (byte for byte,
//! each base named by SHA-256 of its canonical text, as cl pul-wire names
//! it), each text's parse written as XQueryX against the row's by
//! canonical XML — with the counts the runs' floors read.

use weft_xforms::hash;
use xpath_ir::export::Export;
use xpath_ir::judge::Verdict;
use xpath_ir::json::Json;
use xpath_ir::xquery::{run_row_traced, XqSuite};

pub fn sha256(bytes: &[u8]) -> String {
    hash::digest("SHA-256", bytes).unwrap().iter().map(|b| format!("{b:02x}")).collect()
}

pub fn verdict(v: &Verdict) -> (String, String) {
    match v {
        Verdict::Pass => ("pass".into(), String::new()),
        Verdict::Fail(d) => ("fail".into(), d.clone()),
        Verdict::NotYet { bucket, key } => (format!("not-yet:{bucket}"), key.clone()),
    }
}

/// Canonical XML for the XQueryX comparison: each element by its expanded
/// name, its attributes (namespace declarations left out) by expanded name
/// and value, sorted, its character data merged — so two documents that
/// differ in prefixes or in where a namespace is declared compare equal,
/// and nothing else does (Swift's CanonicalXML).
pub fn canonical(text: &str) -> Option<String> {
    use xdm::{Document, NodeKind, NodeRef};
    fn walk(n: NodeRef<'_>, o: &mut String) {
        match n.kind() {
            NodeKind::Document => n.children().for_each(|c| walk(c, o)),
            NodeKind::Element => {
                let q = n.name().unwrap();
                o.push_str(&format!("<{{{}}}{}", q.namespace.as_deref().unwrap_or(""), q.local));
                let mut attrs: Vec<String> = n
                    .attributes()
                    .map(|a| {
                        let q = a.name().unwrap();
                        format!(" {{{}}}{}={:?}", q.namespace.as_deref().unwrap_or(""), q.local, a.string_value())
                    })
                    .collect();
                attrs.sort();
                o.push_str(&attrs.concat());
                o.push('>');
                let mut text = String::new();
                for c in n.children() {
                    if c.kind() == NodeKind::Text {
                        text.push_str(&c.string_value());
                        continue;
                    }
                    if !text.is_empty() {
                        o.push_str(&format!("{text:?}"));
                        text.clear();
                    }
                    walk(c, o);
                }
                if !text.is_empty() {
                    o.push_str(&format!("{text:?}"));
                }
                o.push_str("</>");
            }
            _ => {}
        }
    }
    let doc = Document::parse(text).ok()?;
    let mut o = String::new();
    walk(doc.root_ref(), &mut o);
    Some(o)
}

pub fn xqueryx_outcome(text: &str, expected: Option<&Json>, xml11: bool) -> String {
    use xpath_ir::parse::{read, ReadOptions};
    let want = match expected {
        Some(Json::Str(s)) => s,
        Some(o @ Json::Obj(_)) => {
            if let Some(r) = o.get("no-standard-spelling") {
                // cl plan-0573: this writer's own refusal held to CL's reason,
                // word for word
                let mine = read(text, ReadOptions { mode: xpath_ir::parse::peg::Mode::XQuery, xml11, v40: false, update: false })
                    .ok()
                    .and_then(|(ir, ns)| xpath_ir::parse::xqueryx::write(&ir, &ns).err())
                    .and_then(|e| e.no_standard_spelling);
                return match (mine, r.as_str()) {
                    (Some(m), Some(t)) if m == t => "no-standard-spelling same".into(),
                    (m, _) => format!("no-standard-spelling differs: mine {m:?}, the export's {}", r.to_text()),
                };
            }
            return format!("export-refused: {}", o.get("refused").map(Json::to_text).unwrap_or_default());
        }
        _ => return "export-none".into(),
    };
    let (ir, namespaces) = match read(text, ReadOptions { mode: xpath_ir::parse::peg::Mode::XQuery, xml11, v40: false, update: false }) {
        Ok(r) => r,
        Err(e) if e.code == xpath_ir::parse::actions::XQUF_EVAL => return format!("reader-refused-by-name: {}", e.message),
        Err(e) => return format!("reader-{}: {}", e.code, e.message.chars().take(80).collect::<String>()),
    };
    let mine = match xpath_ir::parse::xqueryx::write(&ir, &namespaces) {
        Ok(t) => t,
        // cl plan-0534: the writer's own refusal of a form Appendix E.1
        // gives no spelling, as CL's
        Err(e) if e.no_standard_spelling.is_some() => return format!("mine-{e}"),
        Err(e) => return format!("emit-unsupported: {e}"),
    };
    match (canonical(&mine), canonical(want)) {
        (None, _) => "mine-not-well-formed".into(),
        (_, None) => "export-not-well-formed".into(),
        (Some(a), Some(b)) if a == b => if mine == *want { "same" } else { "same-canonically" }.into(),
        (Some(a), Some(b)) => {
            let k = a.chars().zip(b.chars()).take_while(|(x, y)| x == y).count();
            format!("differs at {k}: …{} / …{}", a.chars().skip(k.saturating_sub(40)).take(120).collect::<String>(), b.chars().skip(k.saturating_sub(40)).take(120).collect::<String>())
        }
    }
}

/// The lists and after-documents of one row against CL's.
pub fn lists_outcome(row: &Json, trace: &[xpath_ir::update::ListTrace]) -> String {
    let (Some(Json::Arr(updates)), Some(Json::Arr(after))) = (row.get("updates"), row.get("after")) else { return "no-oracle".into() };
    if updates.len() != trace.len() {
        return format!("count {}/{}", trace.len(), updates.len());
    }
    let mut owed = false;
    for (i, (t, (u, a))) in trace.iter().zip(updates.iter().zip(after)).enumerate() {
        let (mine, theirs) = (t.list.to_text(), u.to_text());
        if mine != theirs {
            let k = mine.chars().zip(theirs.chars()).take_while(|(x, y)| x == y).count();
            return format!("list {i} differs at {k}: …{} / …{}", mine.chars().skip(k.saturating_sub(60)).take(200).collect::<String>(), theirs.chars().skip(k.saturating_sub(60)).take(200).collect::<String>());
        }
        // cl plan-0573: a strict or lax list the port wrote and refused
        // unreceived (owed to CL, cl plan-0522): its list compared, its
        // after-document CL's to make
        if t.error.as_deref() == Some(xpath_ir::pul::OWED_UNRECEIVED) {
            owed = true;
            continue;
        }
        // cl plan-0536 (decision 946): an error marked scraped is a message,
        // which no code of this port's matches
        let error = xpath_ir::pul::after_error(a);
        if !error.matches(t.error.as_deref()) {
            let theirs = match error {
                xpath_ir::pul::AfterError::None => "none".to_string(),
                xpath_ir::pul::AfterError::Code(c) => c.to_string(),
                xpath_ir::pul::AfterError::Message(m) => format!("a scraped message ({m})"),
            };
            return format!("after {i} error {} / {theirs}", t.error.as_deref().unwrap_or("none"));
        }
        let mine = Json::Arr(t.trees.iter().map(|x| x.encode()).collect()).to_text();
        let theirs = a.get("trees").map(Json::to_text).unwrap_or_default();
        if mine != theirs {
            let k = mine.chars().zip(theirs.chars()).take_while(|(x, y)| x == y).count();
            return format!("after {i} trees differ at {k}: …{} / …{}", mine.chars().skip(k.saturating_sub(60)).take(200).collect::<String>(), theirs.chars().skip(k.saturating_sub(60)).take(200).collect::<String>());
        }
    }
    if owed { "same owed" } else { "same" }.into()
}

/// One row's line and what the run asserts of it.
pub struct Line {
    /// name, set, CL's verdict, this port's and its detail, the lists, each
    /// text's XQueryX (LABEL a text the run selects by, `other' any other),
    /// tab-separated
    pub text: String,
    /// a list or an after-document differing from CL's
    pub differs: bool,
    /// a selected text's XQueryX differing from CL's, or not written
    pub xqueryx_differs: bool,
    /// the floors' counts: a row CL passes passing, a row with a list
    /// whose lists and afters are CL's, its texts whose XQueryX is CL's
    pub passes: bool,
    pub listed: bool,
    pub texts_same: usize,
}

/// Every row of the export at $QT4_XQUF_CASES one of whose texts HOLDS,
/// as [`Line`]s, LABEL naming those texts; None when the variable is not
/// set (the export is not committed). $XQUF_ORACLE_OUT, when set, has the
/// lines written to it.
pub fn run(holds: fn(&str) -> bool, label: &str) -> Option<Vec<Line>> {
    let Ok(path) = std::env::var("QT4_XQUF_CASES") else {
        eprintln!("skipped: $QT4_XQUF_CASES is not set (the update export is not committed)");
        return None;
    };
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
    let export = Export::parse(&text).expect("an export");
    let mut xs = XqSuite::of(&export).expect("its environments and documents decode");
    xs.digest = sha256;
    let doc = xpath_ir::json::parse(text.trim_end()).expect("the export is JSON");
    let rows: Vec<Json> = doc
        .get("cases")
        .and_then(Json::as_arr)
        .unwrap()
        .iter()
        .filter(|r| r.get("steps").and_then(Json::as_arr).unwrap_or(&[]).iter().chain(r.get("expr")).filter_map(Json::as_str).any(holds))
        .cloned()
        .collect();
    let xs = &xs;
    let rows = &rows;
    let label = label.to_string();
    let lines: Vec<Line> = xpath_ir::parse::on_stack(xpath_ir::parse::STACK, move || {
        rows.iter()
            .map(|row| {
                let s = |k: &str| row.get(k).and_then(Json::as_str).unwrap_or("?").to_string();
                let (v, _, trace) = run_row_traced(xs, row);
                // $XQUF_ORACLE_DUMP (DIR:NAME,…): the named rows' lists and
                // afters as this port made them, one JSON file each
                if let Ok(dump) = std::env::var("XQUF_ORACLE_DUMP") {
                    if let Some((dir, names)) = dump.split_once(':') {
                        if names.split(',').any(|n| n == s("name")) {
                            let json = Json::Arr(trace.iter().map(|t| Json::Obj(vec![("list".into(), t.list.clone()), ("error".into(), t.error.clone().map_or(Json::Null, Json::Str)), ("trees".into(), Json::Arr(t.trees.iter().map(|x| x.encode()).collect()))])).collect());
                            std::fs::write(format!("{dir}/{}.json", s("name")), json.to_text()).unwrap();
                        }
                    }
                }
                let (outcome, detail) = verdict(&v);
                let lists = lists_outcome(row, &trace);
                let xml11 = row.get("dependencies").and_then(|d| d.get("xml-version")).and_then(Json::as_str) == Some("1.1");
                let texts: Vec<&str> = row.get("steps").and_then(Json::as_arr).unwrap_or(&[]).iter().chain(row.get("expr")).filter_map(Json::as_str).collect();
                let steps_x = row.get("steps-xqueryx").and_then(Json::as_arr).unwrap_or(&[]);
                let mut xqx = Vec::new();
                let mut xqueryx_differs = false;
                let mut texts_same = 0;
                for (i, t) in texts.iter().enumerate() {
                    let expected = if i + 1 == texts.len() { row.get("xqueryx") } else { steps_x.get(i) };
                    let o = xqueryx_outcome(t, expected, xml11);
                    let selected = holds(t);
                    xqueryx_differs |= selected && (o.starts_with("differs") || o.starts_with("mine-") || o.starts_with("emit-") || o.starts_with("no-standard-spelling differs"));
                    texts_same += usize::from(o.starts_with("same"));
                    xqx.push(format!("{} {o}", if selected { label.as_str() } else { "other" }));
                }
                let detail = detail.replace(['\t', '\n'], " ");
                let differs = !lists.starts_with("same") && lists != "no-oracle" && !lists.starts_with("count ");
                let passes = s("verdict") == "pass" && outcome == "pass";
                let listed = lists == "same" && row.get("updates").and_then(Json::as_arr).is_some_and(|u| !u.is_empty());
                Line { text: format!("{}\t{}\t{}\t{outcome}\t{detail}\t{lists}\t{}", s("name"), s("set"), s("verdict"), xqx.join(" | ")), differs, xqueryx_differs, passes, listed, texts_same }
            })
            .collect()
    })
    .expect("the runner does not panic");
    if let Ok(out) = std::env::var("XQUF_ORACLE_OUT") {
        std::fs::write(&out, lines.iter().map(|l| format!("{}\n", l.text)).collect::<String>()).unwrap();
    }
    Some(lines)
}

/// The floors' three counts over LINES: passes, rows whose lists are CL's,
/// texts whose XQueryX is CL's.
pub fn floors(lines: &[Line]) -> (usize, usize, usize) {
    (lines.iter().filter(|l| l.passes).count(), lines.iter().filter(|l| l.listed).count(), lines.iter().map(|l| l.texts_same).sum())
}
