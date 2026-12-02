//! cl plan-0443 (decision 717(a); cl plan-0433 R1): the update cases the CL
//! engine exports with the pending update lists it applied — every upd/ row
//! of the qt4 catalogue and every XQUF pin cell, qt4-xquf-cases.json (cl
//! tools/emit-qt3-cases.lisp EXPORT-XQUF-CASES), the list form's version 2 —
//! judged here as a RECEIVER, each list alone:
//!
//! - every row's lists decode and re-encode byte for byte (src/pul.rs), and
//!   every AFTER's trees as nodes;
//! - each list applied by src/pul.rs's `apply' to the device's own bases: a
//!   SOURCE parsed by this port from the export's document the first time a
//!   row names it — its canonical form must have the digest CL wrote, or
//!   the list is refused (Base) — and from then on the engine's own AFTER
//!   tree for it, so every list is judged against the state CL applied it
//!   to; a carried TREE decoded. The outcome is then one of: the engine's
//!   after (SAME, the trees text for text, or the same error code), a kind
//!   the receiver does not apply yet (NOT-YET, by kind), the device's own
//!   parse not the state CL computed against (BASE), or DIFFERS.
//!
//! cl plan-0444 (decision 717(b)) judges each upd/ ROW as well as each list:
//! SAME when every list of the row is, REFUSED when a list is refused by
//! kind, BASE when the device's parse is not CL's state, else DIFFERENT, the
//! lists that differ named; a row whose list is empty or which the band did
//! not run is counted apart. $PUL_ROWS_OUT, when set, names a file the rows'
//! verdicts are written to, one per line (set, name, verdict, detail). The
//! cells K1-K7 (cl plan-0444's record) are reported by name; K7, ALL OR
//! NOTHING, is checked on every list: a refused list leaves the roots as
//! they were.
//!
//! A RATCHET, as tests/xquery_cases.rs is one: SAME may not fall below the
//! floor, DIFFERS and BASE may not rise above their ceilings, all recorded
//! at cl plan-0443 S2. The export is not committed (15 MB): the test reads
//! it from $QT4_XQUF_CASES and skips with a message when it is absent.
//!
//!   QT4_XQUF_CASES=…/qt4-xquf-cases.json cargo test --offline --release -p weft-xforms --features xquf --test pul_export_0443 -- --nocapture
//!
//! cl plan-0522 (decision 853): what an OWED list owes is HANDED to CL. With
//! $PUL_OWED_OUT the run writes each OWED list's `owed_form', a line each
//! (set, name, list index, `owed'); cl tools/emit-qt3-cases.lisp
//! REVALIDATE-OWED-FILE answers them, each revalidated by the engine's own
//! upd:revalidate under its row's schemas; with $PUL_REVALIDATED naming that
//! answers file, each answer is taken in (`receive_revalidated') and the
//! list held to the engine's after to the type — SAME, else named
//! (REVALIDATED_NAMED). The export carries no schema (decision 861):
//! without CL's answers the lists stay OWED, as before.
//!
//!   PUL_OWED_OUT=owed.jsonl … ; cl REVALIDATE-OWED-FILE owed.jsonl answers.jsonl ;
//!   PUL_REVALIDATED=answers.jsonl QT4_XQUF_CASES=… cargo test … --test pul_export_0443
//!
//! A RATCHET RUN behind `xquf' (ADMISSION.md's xquf-eval row): the export
//! stays out of the tree, so the tiers hold the receiver by its own cells.

use std::collections::{BTreeMap, HashMap};
use weft_xforms::hash;
use xpath_ir::export::base64_decode;
use xpath_ir::json::{self, Json};
use xpath_ir::pul::{apply_in_mode, canonical_text, owed_form, receive_revalidated, Applied, Put, Pul, PulError, XNode};

/// Recorded at cl plan-0443 S2 (the export at cl's play/m5-pex, 1,154 lists):
/// 628 the engine's after, 471 refused by kind, 2 BASE, 53 DIFFERS. RAISED at
/// cl plan-0444 S2 (decision 717(b): the receiver's twelve primitives, the
/// whole check set, staged puts), the same export: 1,143 the engine's after
/// (118 of them its error); NONE refused; 2 BASE (id-insert-expr-094,
/// removeType-valskip-ren-003a: cl's own parse gives an xml:id attribute
/// is-id false, and true once fn:id has read the tree — the device answers
/// true, as xml:id 1.0 §4 and XDM 3.1 require: cl's to repair); 9 DIFFERS,
/// none a receiver rule — plan-0440's eight injected faults (K5, K6, K9-K12,
/// K15, K18: an error the pin injects into cl's own apply) and its K13 (a
/// write grant the pin denies inside {tmp}, which the export does not
/// carry). Every upd/ row with lists SAME but the two BASE rows. RAISED at
/// cl plan-0456 S2 (decisions 732 and 733, plan-0444 R4), the export at
/// cl's play/m5-xid (1,155 lists): cl's parse gives an xml:id attribute
/// is-id true, so the two BASE rows are SAME; a renamed copy keeps its old
/// name's binding, here as there; each AFTER of a list holding a put
/// carries the write `grant' it was applied under, which this test's host
/// grants (K13 SAME: FODC0016), and a list whose apply raised what names
/// no error code carries its `fault' — plan-0440's eight injected faults,
/// each EXCLUDED by name, neither SAME nor DIFFERS. NO BASE, NO DIFFERS.
/// EXTENDED at cl plan-0500 (decision 813; cl plan-0480 R2), the export at
/// cl d14bbbb8 (1,192 lists): the 37 lists of the revalidation rows cl
/// plan-0480 made run, applied in strict or lax, were refused by the
/// receiver (DIFFERS 37, red); each is now handed the export's mode and
/// named — REVALIDATION_OWED 36, MODE_REFUSED 1 — the floor unchanged.
/// cl plan-0532 (decision 871): each list handed its own `revalidation',
/// not its row's — REVALIDATION_OWED 37, MODE_REFUSED 0.
// 1,141 (plan-0664, decision 1127; was 1,147, plan-0536): CL's update export at 833d8298
// (qt4-xquf-cases.json 869a9d4d…, 1,186 lists, the 8 plan-0440 fault lists EXCLUDED) has six lists
// fewer than plan-0536's (1,192). All six belong to one row:
//   upd/TransformExpressions id-transform-expr-129, lists 3, 4, 5, 6, 7, 8 (0-based), inserting
//   text 1, 3, 2, 3, 2, 1 into a copied <a/>: its order by key (a copy modify) is now evaluated
//   once per tuple, not once per comparison.
// That is CL plan-0604 (decision 1020, XQuery 3.1 §3.12.8). The port already did it that way.
// A reclassification, not a regression. Each of the six was SAME at 1,147.
const SAME_FLOOR: usize = 1141;
const DIFFERS_CEILING: usize = 0;
const BASE_CEILING: usize = 0;
/// cl plan-0456: the lists excluded by a carried `fault', each named.
const EXCLUDED_CEILING: usize = 8;
/// cl plan-0444: no list is refused by kind, and no upd/ row is DIFFERENT.
const REFUSED_CEILING: usize = 0;
const UPD_DIFFERENT_CEILING: usize = 0;

fn sha256(bytes: &[u8]) -> String {
    hash::digest("SHA-256", bytes).unwrap().iter().map(|b| format!("{b:02x}")).collect()
}

#[derive(Default)]
struct Tally {
    rows: usize,
    with_lists: usize,
    lists: usize,
    re_encoded: usize,
    same: usize,
    same_error: usize,
    base: Vec<String>,
    not_yet: BTreeMap<String, usize>,
    differs: Vec<String>,
    /// cl plan-0456: a list whose AFTER carries a `fault', by name.
    excluded: Vec<String>,
    /// cl plan-0500: a strict or lax list applied and owed revalidation as
    /// the engine's after says (types aside, or its XQDY0027), by name.
    owed: Vec<String>,
    /// cl plan-0500: a list refused because its mode is not the one the
    /// receiver was handed, by name, with both.
    mode_refused: Vec<String>,
    /// cl plan-0522: each OWED list handed to CL ($PUL_OWED_OUT), one line
    /// each: its set, name and list index, and its [`owed_form`].
    handover: Vec<String>,
    /// cl plan-0522: CL's answers ($PUL_REVALIDATED), by set, name and
    /// list index; None when not given.
    answers: Option<HashMap<(String, String, usize), Json>>,
    /// cl plan-0522: an OWED list, CL's answer taken, the engine's after to
    /// the type (its error, or its trees, typed properties and puts).
    revalidated_same: Vec<String>,
    /// cl plan-0522: an OWED list whose answer is not the engine's after,
    /// or that has none, by name.
    revalidated_named: Vec<String>,
    /// K7: a list refused or raising that left a root edited.
    torn: Vec<String>,
    /// Each upd/ row's verdict: (set, name, verdict, detail).
    rows_judged: Vec<(String, String, String, String)>,
    /// Each list's outcome by its row's label, for the cells.
    outcomes: Vec<(String, String)>,
}

/// The device's own parse of the export's document FILE, in version 2's form.
fn own_parse(documents: &Json, file: &str) -> Option<XNode> {
    let b64 = documents.get(file)?.get("base64")?.as_str()?;
    let bytes = base64_decode(b64)?;
    let text = String::from_utf8(bytes).ok()?;
    let doc = xdm::Document::parse(&text).ok()?;
    Some(XNode::of_xdm_typed(&doc.root()))
}

fn judge(row: &Json, documents: &Json, environments: &Json, t: &mut Tally) {
    let label = format!(
        "{} {}",
        row.get("set").or(row.get("pin")).map(Json::to_text).unwrap_or_default(),
        row.get("name").or(row.get("cell")).map(Json::to_text).unwrap_or_default()
    );
    let set = row.get("set").and_then(Json::as_str).unwrap_or("").to_string();
    let name = row.get("name").and_then(Json::as_str).unwrap_or("").to_string();
    let upd = set.starts_with("upd/");
    let (Some(updates), Some(after)) = (row.get("updates").and_then(Json::as_arr), row.get("after").and_then(Json::as_arr)) else {
        if upd {
            t.rows_judged.push((set, name, "not-run".into(), String::new()));
        }
        return;
    };
    t.with_lists += 1;
    if upd && updates.is_empty() {
        t.rows_judged.push((set, name, "empty".into(), String::new()));
        return;
    }
    let mut row_outcomes: Vec<String> = Vec::new();
    // the sources the receiver holds itself, by index: its own parse first
    let sources: Vec<String> = row
        .get("env")
        .and_then(Json::as_str)
        .and_then(|e| environments.get(e))
        .and_then(|e| e.get("sources"))
        .and_then(Json::as_arr)
        .map(|ss| ss.iter().map(|s| s.get("file").and_then(Json::as_str).unwrap_or("").to_string()).collect())
        .unwrap_or_default();
    let mut held: HashMap<usize, XNode> = HashMap::new();
    for (i, (list, want)) in updates.iter().zip(after).enumerate() {
        t.lists += 1;
        // cl plan-0532 (decision 871; cl plan-0521 R2, decision 852): the
        // mode the receiver is handed is the export's for THIS list — its
        // own `revalidation', the mode of the module that made it (a
        // library's copy modify its library's, XQUF 3.0 §5.6) — not the
        // row's `settings', which state its main module's alone (XQUF 3.0
        // §2.5); until cl plan-0532 the row's, which refused
        // revalidate-valtrans-ins-003's strict list as handed skip
        let mode = list.get("revalidation").and_then(Json::as_str).unwrap_or("skip");
        let pul = Pul::decode(list).unwrap_or_else(|e| panic!("{label} list {i}: {e:?}"));
        assert_eq!(pul.encode().to_text(), list.to_text(), "{label} list {i}: re-encode");
        t.re_encoded += 1;
        let want_trees: Vec<XNode> =
            want.get("trees").and_then(Json::as_arr).unwrap().iter().map(|n| XNode::decode(n).unwrap_or_else(|e| panic!("{label} after {i}: {e:?}"))).collect();
        // cl plan-0536 (decision 946): an error marked scraped is a message,
        // never a code (below: excluded by name, as a fault is)
        let want_error = match xpath_ir::pul::after_error(want) {
            xpath_ir::pul::AfterError::Code(c) => Some(c),
            _ => None,
        };
        let want_puts: Vec<String> = want.get("puts").and_then(Json::as_arr).map(|ps| ps.iter().filter_map(|p| p.as_str().map(str::to_string)).collect()).unwrap_or_default();
        let mut roots: Vec<XNode> = Vec::new();
        let mut unparsed = false;
        for b in &pul.bases {
            roots.push(match (b.source, &b.tree) {
                (Some(s), _) => match held.get(&s).cloned().or_else(|| own_parse(documents, &sources[s])) {
                    Some(n) => n,
                    None => {
                        unparsed = true;
                        XNode::Document { children: Vec::new() }
                    }
                },
                (None, Some(tree)) => tree.clone(),
                (None, None) => panic!("{label} list {i}: base {} has neither source nor tree", b.id),
            });
        }
        // cl plan-0456: an AFTER that is a `fault' is what no receiver
        // reproduces — excluded, by name; the next list starts from the
        // engine's own after as ever
        if let Some(fault) = want.get("fault").and_then(Json::as_str) {
            t.excluded.push(format!("{label} list {i}: {fault}"));
            t.outcomes.push((label.clone(), "EXCLUDED".to_string()));
            row_outcomes.push("SAME (excluded)".to_string());
            for (b, tree) in pul.bases.iter().zip(&want_trees) {
                if let Some(s) = b.source {
                    held.insert(s, tree.clone());
                }
            }
            continue;
        }
        // cl plan-0536 (decision 946): an AFTER whose error is pul-wire's
        // scrape of a condition carrying no code names a message no receiver
        // raises as a code — excluded, by name, as a fault is
        if let xpath_ir::pul::AfterError::Message(m) = xpath_ir::pul::after_error(want) {
            t.excluded.push(format!("{label} list {i}: scraped: {m}"));
            t.outcomes.push((label.clone(), "EXCLUDED".to_string()));
            row_outcomes.push("SAME (excluded)".to_string());
            for (b, tree) in pul.bases.iter().zip(&want_trees) {
                if let Some(s) = b.source {
                    held.insert(s, tree.clone());
                }
            }
            continue;
        }
        // the write grant the AFTER carries (a list holding a put), else
        // the test host's own
        let carried = want.get("grant").cloned();
        let grant = move |uri: &str| match &carried {
            None => granted(uri),
            Some(Json::Bool(b)) => *b,
            Some(Json::Str(dir)) => uri.starts_with(dir.as_str()) || uri.starts_with(&format!("file://{dir}")),
            Some(_) => false,
        };
        let before: Vec<String> = roots.iter().map(canonical_text).collect();
        let before_roots = roots.clone();
        let got = if unparsed { Err(PulError::Base(usize::MAX)) } else { apply_in_mode(&pul, &mut roots, &sha256, Some(&grant), None, mode) };
        if got.is_err() && !roots.iter().map(canonical_text).eq(before.iter().cloned()) {
            t.torn.push(format!("{label} list {i}: {got:?}"));
        }
        let outcome = match (&got, want_error) {
            // cl plan-0500: a strict or lax list, applied and NOT revalidated
            // (CL's), owed revalidation where the engine revalidated: its
            // after-document the engine's but for what revalidation writes,
            // or the engine's revalidation refused it (XQDY0027)
            (Ok(a), w) if a.mode != "skip" && owed_as_engine(a, w, &roots, &want_trees, &want_puts).is_some() => {
                let supplied = owed_as_engine(a, w, &roots, &want_trees, &want_puts).unwrap_or_default();
                let outcome = format!("OWED{}{}", w.map(|c| format!(" {c}")).unwrap_or_default(), supplied);
                t.owed.push(format!("{label} list {i}: {outcome}"));
                hand_over(a, &roots, &before_roots, (&set, &name, i), (w, &want_trees, &want_puts), t);
                outcome
            }
            (Ok(Applied { puts, .. }), None) if roots.iter().map(canonical_text).eq(want_trees.iter().map(canonical_text)) && puts.iter().map(|p: &Put| &p.text).eq(want_puts.iter()) => {
                t.same += 1;
                "SAME".to_string()
            }
            (Err(PulError::Code(c, _)), Some(w)) if *c == w => {
                t.same_error += 1;
                format!("SAME {w}")
            }
            (Err(PulError::NotYet(k) | PulError::Ungranted(k)), _) => {
                *t.not_yet.entry(k.clone()).or_default() += 1;
                format!("REFUSED {k}")
            }
            (Err(PulError::Base(_)), _) => {
                t.base.push(format!("{label} list {i}"));
                "BASE".to_string()
            }
            (Err(PulError::Revalidation(m)), _) => {
                t.mode_refused.push(format!("{label} list {i}: {m}"));
                format!("MODE {m}")
            }
            _ => {
                let (g, w) = (roots.iter().map(canonical_text).collect::<Vec<_>>().concat(), want_trees.iter().map(canonical_text).collect::<Vec<_>>().concat());
                t.differs.push(format!("{label} list {i}: {got:?}, the engine's error {want_error:?}{}", divergence(&g, &w)));
                format!("DIFFERENT list {i}: {}, the engine's error {want_error:?}", short(&got))
            }
        };
        t.outcomes.push((label.clone(), outcome.clone()));
        row_outcomes.push(outcome);
        // the next list of the row starts from the engine's own after
        for (b, tree) in pul.bases.iter().zip(&want_trees) {
            if let Some(s) = b.source {
                held.insert(s, tree.clone());
            }
        }
    }
    if upd {
        let verdict = if row_outcomes.iter().all(|o| o.starts_with("SAME")) {
            "SAME"
        } else if row_outcomes.iter().any(|o| o.starts_with("REFUSED")) {
            "REFUSED"
        } else if row_outcomes.iter().any(|o| o == "BASE") {
            "BASE"
        } else if row_outcomes.iter().any(|o| o.starts_with("MODE")) {
            "MODE"
        } else if row_outcomes.iter().all(|o| o.starts_with("SAME") || o.starts_with("OWED")) {
            "OWED"
        } else {
            "DIFFERENT"
        };
        let detail: Vec<String> = row_outcomes.into_iter().filter(|o| !o.starts_with("SAME")).collect();
        t.rows_judged.push((set, name, verdict.into(), detail.join("; ")));
    }
}

/// cl plan-0522 (decision 853): an OWED list's [`owed_form`] handed to CL
/// (written for $PUL_OWED_OUT), and CL's answer, where given, taken into
/// the device's roots (`receive_revalidated') and held to the engine's AFTER
/// to the type: its error and the roots as they were, or no error and every
/// tree (types and typed properties included) and put the engine's — SAME,
/// else named.
fn hand_over(a: &Applied, roots: &[XNode], before: &[XNode], (set, name, i): (&str, &str, usize), (want_error, want_trees, want_puts): (Option<&str>, &[XNode], &[String]), t: &mut Tally) {
    let Some(form) = owed_form(a, roots) else { return };
    let key = |k: &str, v: Json| (k.to_string(), v);
    t.handover.push(Json::Obj(vec![key("set", Json::Str(set.into())), key("name", Json::Str(name.into())), key("list", Json::Num(i.to_string())), key("owed", form)]).to_text());
    let Some(answers) = &t.answers else { return };
    let label = format!("{set} {name} list {i}");
    let Some(answer) = answers.get(&(set.to_string(), name.to_string(), i)) else {
        t.revalidated_named.push(format!("{label}: no answer"));
        return;
    };
    let mut got = roots.to_vec();
    let received = receive_revalidated(answer, a, &mut got, before);
    let trees_same = got.iter().map(canonical_text).eq(want_trees.iter().map(canonical_text));
    match (&received, want_error) {
        (Err(PulError::Code(c, _)), Some(w)) if *c == w && trees_same => t.revalidated_same.push(format!("{label}: SAME {w}")),
        (Ok(()), None) if trees_same && a.puts.iter().map(|p| &p.text).eq(want_puts.iter()) => t.revalidated_same.push(format!("{label}: SAME")),
        _ => {
            let (g, w) = (got.iter().map(canonical_text).collect::<Vec<_>>().concat(), want_trees.iter().map(canonical_text).collect::<Vec<_>>().concat());
            t.revalidated_named.push(format!("{label}: {}, the engine's error {want_error:?}{}", short_received(&received), divergence(&g, &w)));
        }
    }
}

/// A received answer in a line.
fn short_received(r: &Result<(), PulError>) -> String {
    match r {
        Ok(()) => "revalidated, another tree".to_string(),
        Err(e) => format!("{e:?}").chars().take(160).collect(),
    }
}

/// CL's answers file ($PUL_REVALIDATED, cl plan-0522): one JSON object a
/// line, its set, name, list index and `answer'.
fn read_answers(path: &str) -> HashMap<(String, String, usize), Json> {
    let text = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{path}: {e}"));
    text.lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| {
            let j = json::parse(l).unwrap_or_else(|e| panic!("{path}: {e:?}"));
            let text = |k: &str| j.get(k).and_then(Json::as_str).unwrap_or_else(|| panic!("{path}: no {k}")).to_string();
            let list = j.get("list").map(Json::to_text).and_then(|n| n.parse().ok()).unwrap_or_else(|| panic!("{path}: no list"));
            ((text("set"), text("name"), list), j.get("answer").cloned().unwrap_or_else(|| panic!("{path}: no answer")))
        })
        .collect()
}

/// X with every type annotation and typed property left out: what
/// revalidation writes (XQUF 3.0 §8.2.4), so the receiver's after-document
/// of a strict or lax list is held to the engine's in everything else.
fn untyped(x: &XNode) -> XNode {
    match x {
        XNode::Document { children } => XNode::Document { children: children.iter().map(untyped).collect() },
        XNode::Element { name, namespaces, attributes, children, .. } => XNode::Element {
            name: name.clone(),
            ty: String::new(),
            typed: None,
            namespaces: namespaces.clone(),
            attributes: attributes.iter().map(untyped).collect(),
            children: children.iter().map(untyped).collect(),
        },
        XNode::Attribute { name, value, .. } => XNode::Attribute { name: name.clone(), ty: String::new(), typed: None, value: value.clone() },
        other => other.clone(),
    }
}

/// The attributes the engine's tree W holds and the device's G does not,
/// each `+@NAME', where G and W are otherwise the same tree (types aside):
/// None where they part otherwise.
fn supplied_attributes(g: &XNode, w: &XNode, out: &mut Vec<String>) -> Option<()> {
    match (g, w) {
        (XNode::Document { children: gc }, XNode::Document { children: wc }) => {
            (gc.len() == wc.len()).then_some(())?;
            gc.iter().zip(wc).try_for_each(|(g, w)| supplied_attributes(g, w, out))
        }
        (XNode::Element { name: gn, namespaces: gs, attributes: ga, children: gc, .. }, XNode::Element { name: wn, namespaces: ws, attributes: wa, children: wc, .. }) => {
            (gn == wn && gs == ws && gc.len() == wc.len()).then_some(())?;
            let mut ga = ga.iter().peekable();
            for a in wa {
                if ga.peek().is_some_and(|g| canonical_text(&untyped(g)) == canonical_text(&untyped(a))) {
                    ga.next();
                } else if let XNode::Attribute { name, .. } = a {
                    out.push(format!("+@{}", name.local));
                } else {
                    return None;
                }
            }
            ga.next().is_none().then_some(())?;
            gc.iter().zip(wc).try_for_each(|(g, w)| supplied_attributes(g, w, out))
        }
        (g, w) => (canonical_text(&untyped(g)) == canonical_text(&untyped(w))).then_some(()),
    }
}

/// cl plan-0500: A, a strict or lax list's application, is what the engine
/// did before it revalidated — a base owed revalidation, and either the
/// engine's after-document types aside, with its puts (no error), or the
/// engine's revalidation refusing the tree (XQDY0027, XQUF 3.0 §8.2.4).
/// Some(what revalidation added beside the types: the attributes it
/// supplied, ` +@NAME' each, a schema's default for one the list deleted),
/// else None.
fn owed_as_engine(a: &Applied, want_error: Option<&str>, roots: &[XNode], want_trees: &[XNode], want_puts: &[String]) -> Option<String> {
    if a.owed.is_empty() {
        return None;
    }
    match want_error {
        None => {
            let mut supplied = Vec::new();
            (roots.len() == want_trees.len()).then_some(())?;
            roots.iter().zip(want_trees).try_for_each(|(g, w)| supplied_attributes(g, w, &mut supplied))?;
            a.puts.iter().map(|p| &p.text).eq(want_puts.iter()).then_some(())?;
            Some(supplied.iter().map(|s| format!(" {s}")).collect())
        }
        Some("XQDY0027") => Some(String::new()),
        Some(_) => None,
    }
}

/// Where the device's trees (G) first part from the engine's (W), when
/// both applied: a window of each text around the first differing byte.
fn divergence(g: &str, w: &str) -> String {
    if g == w {
        return String::new();
    }
    let at = g.bytes().zip(w.bytes()).position(|(a, b)| a != b).unwrap_or(g.len().min(w.len()));
    let window = |s: &str| {
        let from = (at.saturating_sub(100)..=at).find(|&i| s.is_char_boundary(i)).unwrap_or(0);
        s[from..].chars().take(220).collect::<String>()
    };
    format!("\n    device: …{}\n    engine: …{}", window(g), window(w))
}

/// The storage the test's host grants a put (cl plan-0444): the temporary
/// directories cl's pins write in, `{tmp}' in the export, and nowhere else
/// — the qt4 catalogue's sandpit included, which cl's host refuses
/// (FODC0016, cl plan-0443 S2). The export does not carry a cell's grant.
fn granted(uri: &str) -> bool {
    uri.starts_with("file://{tmp}/") || uri.starts_with("{tmp}/")
}

/// An outcome in a line: a refusal's or an error's code and message, cut.
fn short(got: &Result<Applied, PulError>) -> String {
    let s = match got {
        Ok(Applied { puts, .. }) if !puts.is_empty() => format!("applied, puts {:?}", puts.iter().map(|p| &p.text).collect::<Vec<_>>()),
        Ok(_) => "applied, another tree".to_string(),
        Err(e) => format!("{e:?}"),
    };
    s.chars().take(160).collect()
}

/// cl plan-0500 (decision 813): the 37 lists of the revalidation rows the
/// export carries since cl plan-0480 (upd/RevalidationDeclaration + the set
/// named here), each the receiver's outcome, by name. 36 OWED, applied and
/// not revalidated — the bases named owed — of which 13 are the engine's
/// after but for the types revalidation writes, 2 that and the attribute
/// TAX, whose default books.xsd supplies to an ITEM the list deleted it
/// from, and 21 the engine's revalidation refused (XQDY0027); and 1 refused
/// by the mode check: applied strict by its library module's copy modify
/// (XQUF 3.0 §5.6), where the export's row declares its main module's skip.
/// cl plan-0532 (decision 871): that list handed its own mode, strict, is
/// OWED too — 37, 22 of them the engine's XQDY0027.
const REVALIDATION_OWED: &[(&str, &str, &str)] = &[
    ("Strict", "revalidate-valstrict-del-001", "OWED XQDY0027"),
    ("Strict", "revalidate-valstrict-del-002", "OWED"),
    ("Strict", "revalidate-valstrict-del-003", "OWED XQDY0027"),
    ("Strict", "revalidate-valstrict-del-004", "OWED +@TAX"),
    ("Strict", "revalidate-valstrict-ins-001", "OWED XQDY0027"),
    ("Strict", "revalidate-valstrict-ins-002", "OWED XQDY0027"),
    ("Strict", "revalidate-valstrict-ins-003", "OWED"),
    ("Strict", "revalidate-valstrict-ins-004", "OWED XQDY0027"),
    ("Strict", "revalidate-valstrict-ins-005", "OWED"),
    ("Strict", "revalidate-valstrict-ins-006", "OWED XQDY0027"),
    ("Strict", "revalidate-valstrict-ins-007", "OWED"),
    ("Strict", "revalidate-valstrict-ren-001", "OWED XQDY0027"),
    ("Strict", "revalidate-valstrict-ren-002", "OWED XQDY0027"),
    ("Strict", "revalidate-valstrict-ren-003", "OWED"),
    ("Strict", "revalidate-valstrict-repnode-001", "OWED XQDY0027"),
    ("Strict", "revalidate-valstrict-repnode-002", "OWED XQDY0027"),
    ("Strict", "revalidate-valstrict-repnode-003", "OWED"),
    ("Strict", "revalidate-valtrans-ins-001", "OWED XQDY0027"),
    ("Strict", "revalidate-valtrans-ins-002", "OWED"),
    ("Lax", "revalidate-vallax-del-001", "OWED XQDY0027"),
    ("Lax", "revalidate-vallax-del-002", "OWED"),
    ("Lax", "revalidate-vallax-del-003", "OWED XQDY0027"),
    ("Lax", "revalidate-vallax-del-004", "OWED +@TAX"),
    ("Lax", "revalidate-vallax-ins-001", "OWED XQDY0027"),
    ("Lax", "revalidate-vallax-ins-002", "OWED XQDY0027"),
    ("Lax", "revalidate-vallax-ins-003", "OWED"),
    ("Lax", "revalidate-vallax-ins-004", "OWED XQDY0027"),
    ("Lax", "revalidate-vallax-ins-005", "OWED"),
    ("Lax", "revalidate-vallax-ins-006", "OWED XQDY0027"),
    ("Lax", "revalidate-vallax-ins-007", "OWED"),
    ("Lax", "revalidate-vallax-ren-001", "OWED XQDY0027"),
    ("Lax", "revalidate-vallax-ren-002", "OWED XQDY0027"),
    ("Lax", "revalidate-vallax-ren-003", "OWED"),
    ("Lax", "revalidate-vallax-repnode-001", "OWED XQDY0027"),
    ("Lax", "revalidate-vallax-repnode-002", "OWED XQDY0027"),
    ("Lax", "revalidate-vallax-repnode-003", "OWED"),
    // cl plan-0532 (decision 871): handed its own strict, not its row's skip
    ("StrictandSkip", "revalidate-valtrans-ins-003", "OWED XQDY0027"),
];
/// cl plan-0522 (decision 853): the OWED lists whose answer from CL, taken
/// in, is not the engine's after to the type — each by name. None: all 36
/// are the engine's, the 21 refused (XQDY0027, the roots put back) and the
/// 15 revalidated (TAX's default supplied by CL's revalidation, as by the
/// engine's).
const REVALIDATED_NAMED: &[&str] = &[];
/// cl plan-0532 (decision 871): none — each list is handed its own mode, so
/// revalidate-valtrans-ins-003's strict list (its library's copy modify) is
/// OWED, not refused as handed its row's skip.
const MODE_REFUSED: &[(&str, &str, &str)] = &[];

/// Each named list's label, as [`judge`] writes it.
fn named(lists: &[(&str, &str, &str)]) -> Vec<String> {
    let mut v: Vec<String> = lists.iter().map(|(set, name, outcome)| format!("\"upd/RevalidationDeclaration{set}\" \"{name}\" list 0: {outcome}")).collect();
    v.sort();
    v
}

/// cl plan-0444's cells, by the row each is.
const CELLS: &[(&str, &str, &str)] = &[
    ("K1", "\"upd/ReplaceNode\" \"id-replace-expr-001\"", "a replaceNode list"),
    ("K2", "\"upd/RenameExpressions\" \"id-rename-expr-065\"", "XUDY0021: two attributes of one name"),
    ("K3", "\"upd/NSBindingConflictErrs\" \"namespace-errors-q13\"", "XUDY0024: conflicting bindings"),
    ("K4", "\"upd/fnput-document\" \"fn-put-012\"", "XUDY0031: two puts to one URI"),
    ("K5", "\"upd/RevalidationDeclarationSkip\" \"removeType-valskip-del-001\"", "delete's removeType of its parent"),
    ("K6", "\"upd/RenameExpressions\" \"id-rename-expr-029\"", "a rename's namespaces"),
];

#[test]
fn the_update_export_holds_the_receiver() {
    let Ok(path) = std::env::var("QT4_XQUF_CASES") else {
        eprintln!("skipped: $QT4_XQUF_CASES is not set (the update export is not committed)");
        return;
    };
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
    let export = json::parse(text.trim_end()).expect("the export is JSON");
    assert_eq!(export.get("format").and_then(Json::as_str), Some("xquf-cases"));
    let documents = export.get("documents").unwrap();
    let environments = export.get("environments").unwrap();
    let mut t = Tally::default();
    // cl plan-0522: CL's answers to the handover, where given
    t.answers = std::env::var("PUL_REVALIDATED").ok().map(|p| read_answers(&p));
    for key in ["cases", "pin-cells"] {
        for row in export.get(key).and_then(Json::as_arr).unwrap() {
            t.rows += 1;
            judge(row, documents, environments, &mut t);
        }
    }
    println!(
        "PUL-EXPORT rows {}, with lists {}, lists {} (re-encoded {}): SAME {} (the engine's error {}), BASE {}, DIFFERS {}, EXCLUDED {}",
        t.rows,
        t.with_lists,
        t.lists,
        t.re_encoded,
        t.same + t.same_error,
        t.same_error,
        t.base.len(),
        t.differs.len(),
        t.excluded.len()
    );
    for (k, n) in &t.not_yet {
        println!("PUL-EXPORT not yet {n}\t{k}");
    }
    for b in &t.base {
        println!("PUL-EXPORT BASE {b}");
    }
    for d in t.differs.iter().take(200) {
        println!("PUL-EXPORT DIFFERS {d}");
    }
    for x in &t.excluded {
        println!("PUL-EXPORT EXCLUDED {x}");
    }
    println!("PUL-EXPORT REVALIDATION OWED {}, refused by the mode {}", t.owed.len(), t.mode_refused.len());
    for x in &t.owed {
        println!("PUL-EXPORT OWED {x}");
    }
    for x in &t.mode_refused {
        println!("PUL-EXPORT MODE {x}");
    }
    if let Ok(out) = std::env::var("PUL_OWED_OUT") {
        std::fs::write(&out, t.handover.iter().map(|l| format!("{l}\n")).collect::<String>()).unwrap_or_else(|e| panic!("{out}: {e}"));
        println!("PUL-EXPORT HANDED TO CL {} lists, {out}", t.handover.len());
    }
    if t.answers.is_some() {
        println!("PUL-EXPORT REVALIDATED BY CL: SAME {}, named {}", t.revalidated_same.len(), t.revalidated_named.len());
        for x in &t.revalidated_same {
            println!("PUL-EXPORT REVALIDATED {x}");
        }
        for x in &t.revalidated_named {
            println!("PUL-EXPORT REVALIDATED NAMED {x}");
        }
    }
    for (k, label, what) in CELLS {
        let got: Vec<&str> = t.outcomes.iter().filter(|(l, _)| l == label).map(|(_, o)| o.as_str()).collect();
        println!("PUL-CELL {k} {label} ({what}): {got:?}");
    }
    println!("PUL-CELL K7 all or nothing: {} refused lists left a root edited {:?}", t.torn.len(), t.torn);
    let mut by: BTreeMap<&str, usize> = BTreeMap::new();
    for (_, _, v, _) in &t.rows_judged {
        *by.entry(v.as_str()).or_default() += 1;
    }
    println!("PUL-ROWS upd/ rows {}: {by:?}", t.rows_judged.len());
    if let Ok(out) = std::env::var("PUL_ROWS_OUT") {
        let text: String = t.rows_judged.iter().map(|(s, n, v, d)| format!("{s}\t{n}\t{v}\t{d}\n")).collect();
        std::fs::write(&out, text).unwrap_or_else(|e| panic!("{out}: {e}"));
    }
    assert_eq!(t.re_encoded, t.lists, "every list re-encodes");
    assert!(t.same + t.same_error >= SAME_FLOOR, "SAME {} below the floor {SAME_FLOOR}", t.same + t.same_error);
    assert!(t.differs.len() <= DIFFERS_CEILING, "DIFFERS {} above the ceiling {DIFFERS_CEILING}", t.differs.len());
    assert!(t.base.len() <= BASE_CEILING, "BASE {} above the ceiling {BASE_CEILING}", t.base.len());
    assert!(t.excluded.len() <= EXCLUDED_CEILING, "EXCLUDED {} above the ceiling {EXCLUDED_CEILING}: {:?}", t.excluded.len(), t.excluded);
    assert!(t.torn.is_empty(), "K7: a refused list left a root edited: {:?}", t.torn);
    let (mut owed, mut mode_refused) = (t.owed.clone(), t.mode_refused.clone());
    owed.sort();
    mode_refused.sort();
    assert_eq!(owed, named(REVALIDATION_OWED), "cl plan-0500: the lists owed revalidation, by name");
    assert_eq!(mode_refused, named(MODE_REFUSED), "cl plan-0500: the lists refused by the mode they were handed, by name");
    // cl plan-0522: every OWED list handed over; with CL's answers, each the
    // engine's after to the type or named
    assert_eq!(t.handover.len(), t.owed.len(), "cl plan-0522: every OWED list handed to CL");
    if t.answers.is_some() {
        let named: Vec<String> = t.revalidated_named.iter().map(|n| n.split(':').next().unwrap_or_default().to_string()).collect();
        assert_eq!(named, REVALIDATED_NAMED, "cl plan-0522: the OWED lists CL's answer leaves other than the engine's after, by name: {:?}", t.revalidated_named);
        assert_eq!(t.revalidated_same.len() + t.revalidated_named.len(), t.owed.len(), "cl plan-0522: each OWED list SAME or named");
    }
    // cl plan-0548 (decisions 906, 907): from version 3 every case row the
    // reader read states its main module's revalidation mode in `settings',
    // the default skip where it declares none (XQUF 3.0 §5.6), and a library
    // module its own settings — revalidate-valtrans-ins-003's library its
    // declared strict and construction strip, which its one list was applied
    // in (decision 871 hands each list its own `revalidation')
    let version = export.get("version").map(|v| v.to_text()).unwrap_or_default();
    let mut modes: BTreeMap<String, usize> = BTreeMap::new();
    let mut libraries: Vec<String> = Vec::new();
    for row in export.get("cases").and_then(Json::as_arr).unwrap() {
        let ir = row.get("ir");
        if ir.is_none_or(|j| *j == Json::Null) || ir.and_then(|j| j.get("h")).and_then(Json::as_str) == Some("static-error") {
            continue;
        }
        let mode = row.get("settings").and_then(|s| s.get("revalidation")).and_then(Json::as_str).unwrap_or("(none)");
        *modes.entry(mode.to_string()).or_default() += 1;
        for m in row.get("modules").and_then(Json::as_arr).unwrap_or(&[]) {
            let settings = m.get("module").and_then(|x| x.get("settings"));
            let field = |j: &Json, k: &str| j.get(k).and_then(Json::as_str).unwrap_or("").to_string();
            libraries.push(format!("{} {}: {}", field(row, "name"), field(m, "file"), settings.map(Json::to_text).unwrap_or("(none)".into())));
        }
    }
    println!("PUL-EXPORT SETTINGS version {version}: rows by their main module's revalidation {modes:?}");
    for l in &libraries {
        println!("PUL-EXPORT LIBRARY {l}");
    }
    if version.parse::<u32>().unwrap_or(0) >= 3 {
        assert!(!modes.contains_key("(none)"), "cl plan-0548: every row read states its main module's revalidation mode: {modes:?}");
        let ins = libraries.iter().find(|l| l.starts_with("revalidate-valtrans-ins-003 ")).expect("cl plan-0548: ins-003's library");
        assert!(ins.contains(r#""revalidation":"strict""#) && ins.contains(r#""construction-mode":"strip""#), "cl plan-0548: ins-003's library strict and strip: {ins}");
    }
    let refused: usize = t.not_yet.values().sum();
    assert!(refused <= REFUSED_CEILING, "{refused} lists refused by kind, above the ceiling {REFUSED_CEILING}");
    let different = t.rows_judged.iter().filter(|(_, _, v, _)| v == "DIFFERENT").count();
    assert!(different <= UPD_DIFFERENT_CEILING, "{different} upd/ rows DIFFERENT, above the ceiling {UPD_DIFFERENT_CEILING}");
    for (k, label, what) in CELLS {
        let got: Vec<&str> = t.outcomes.iter().filter(|(l, _)| l == label).map(|(_, o)| o.as_str()).collect();
        assert!(!got.is_empty() && got.iter().all(|o| o.starts_with("SAME")), "{k} {label} ({what}): {got:?}");
    }
}
