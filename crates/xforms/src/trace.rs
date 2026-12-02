//! The trace replay's script runner (cl plan-0240): a script's steps on a
//! FormModel, written as the trace the CL oracle's side writes
//! (tools/xforms-trace.lisp), so the two compare line by line.
//!
//! THE TRACE, one line each:
//!   > STEP            the step (init first), escaped
//!   = RESULT          its result: ok, true / false, a value, or the halt
//!                     (fatal EVENT, lens BIND LENS, unsupported WHAT, error …;
//!                     probe EXPR for a probe's own failure, decision 459;
//!                     halted EVENT for an operation a halted model refuses,
//!                     decision 495)
//!   f FRAME           a frame step's frame
//!   e NAME TARGET     each event dispatched since (target: key, id or name)
//!   m LEVEL TEXT      each message shown since
//!   b REV rebuilt=B   each change batch published since, then its entries:
//!     v KEY NODE        a value, under its bind key (- for none)
//!     s KEY NODE MIP V  a state change
//!     i KEY NODE AFTER  an insert in repeat KEY after AFTER (- for none)
//!     d NODE            a delete
//! A script's optional first line `language 4.0' (cl plan-0342, before its
//! form head) makes the model with HostOptions' language_version XPath 4.0,
//! as the oracle's :EXPRESSION-PROFILE :XPATH-4.0; without it, 3.1.
//! A NODE is its instance's key and its steps (LOCAL[k], @LOCAL, text()),
//! `detached' for a node no instance holds, `?' for a position it has not.
//! Escaped: \ as \\, newline \n, tab \t, carriage return \r.

use crate::dom::{Kind, NodeId};
use crate::eval::XItem;
use crate::model::{FormModel, Generation, Halt, HostOptions, StateValue};
use crate::scene::SceneProducer;
use crate::targets::Verb;

pub fn esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\t' => o.push_str("\\t"),
            '\r' => o.push_str("\\r"),
            _ => o.push(c),
        }
    }
    o
}

fn outcome(h: &Halt) -> String {
    match h {
        Halt::Fatal { event, .. } => format!("fatal {event}"),
        Halt::Lens { bind, lens } => format!("lens {bind} {lens}"),
        Halt::Unsupported { what, .. } => format!("unsupported {what}"),
        Halt::Probe { expr, .. } => format!("probe {}", esc(expr)),
        Halt::Halted { event } => format!("halted {event}"),
        Halt::Error(m) => format!("error {}", esc(m.lines().next().unwrap_or(""))),
    }
}

/// NODE as the trace names it.
pub fn node_label(fm: &FormModel, node: Option<NodeId>) -> String {
    let Some(node) = node else { return "-".into() };
    let mut steps = Vec::new();
    let mut x = Some(node);
    while let Some(n) = x {
        let step = match fm.store.kind(n) {
            Kind::Attribute => format!("@{}", fm.store.local_name(n)),
            Kind::Text => "text()".into(),
            Kind::Element => {
                let pos = fm.store.parent(n).and_then(|p| {
                    let same: Vec<NodeId> = fm.store.children(p).into_iter().filter(|c| fm.store.kind(*c) == Kind::Element && fm.store.local_name(*c) == fm.store.local_name(n) && fm.store.namespace_uri(*c) == fm.store.namespace_uri(n)).collect();
                    same.iter().position(|c| *c == n)
                });
                format!("{}[{}]", fm.store.local_name(n), pos.map(|p| (p + 1).to_string()).unwrap_or_else(|| "?".into()))
            }
            _ => break,
        };
        steps.push(step);
        x = fm.store.parent(n);
    }
    steps.reverse();
    format!("{}/{}", fm.instance_key(node).unwrap_or_else(|| "detached".into()), steps.join("/"))
}

fn bool_text(b: bool) -> &'static str {
    if b {
        "true"
    } else {
        "false"
    }
}

/// VERB KEY REST: the first two words and the rest of the line.
fn split_step(line: &str) -> (String, Option<String>, Option<String>) {
    match line.split_once(' ') {
        None => (line.to_string(), None, None),
        Some((v, after)) => match after.split_once(' ') {
            None => (v.to_string(), Some(after.to_string()), None),
            Some((k, r)) => (v.to_string(), Some(k.to_string()), Some(r.to_string())),
        },
    }
}

fn joined(key: &Option<String>, rest: &Option<String>) -> String {
    match (key, rest) {
        (Some(k), Some(r)) => format!("{k} {r}"),
        (Some(k), None) => k.clone(),
        (None, _) => String::new(),
    }
}

struct Seen {
    events: usize,
    messages: usize,
    batches: usize,
}

fn deltas(fm: &FormModel, seen: &mut Seen, out: &mut Vec<String>) {
    let st = fm.st.borrow();
    for (n, t) in &st.trace[seen.events..] {
        out.push(format!("e {n} {}", esc(t)));
    }
    seen.events = st.trace.len();
    for (l, t) in &st.messages[seen.messages..] {
        out.push(format!("m {l} {}", esc(t)));
    }
    seen.messages = st.messages.len();
    let batches = st.batches[seen.batches..].to_vec();
    seen.batches = st.batches.len();
    drop(st);
    for b in batches {
        out.push(format!("b {} rebuilt={}", b.revision, bool_text(b.rebuilt)));
        for (k, n) in &b.values {
            out.push(format!("  v {} {}", k.as_deref().unwrap_or("-"), node_label(fm, Some(*n))));
        }
        for (k, n, mip, v) in &b.states {
            let v = match v {
                StateValue::Bool(b) => bool_text(*b).to_string(),
                StateValue::Validity(v) => v.name().to_string(),
            };
            out.push(format!("  s {} {} {mip} {v}", k.as_deref().unwrap_or("-"), node_label(fm, Some(*n))));
        }
        for (k, n, after) in &b.inserted {
            out.push(format!("  i {} {} {}", k.as_deref().unwrap_or("-"), node_label(fm, Some(*n)), node_label(fm, *after)));
        }
        for n in &b.deleted {
            out.push(format!("  d {}", node_label(fm, Some(*n))));
        }
    }
}

/// The first node of a host's probe of EXPR (FORM-MODEL-EVAL).
fn first_node(fm: &FormModel, expr: &str) -> Result<Option<NodeId>, Halt> {
    Ok(fm.form_model_eval(expr)?.into_iter().find_map(|i| if let XItem::Node(n) = i { Some(n) } else { None }))
}

fn run_step(fm: &FormModel, producer: &mut Option<SceneProducer>, verb: &str, key: &Option<String>, rest: &Option<String>) -> Result<String, Halt> {
    let k = key.clone().unwrap_or_default();
    Ok(match verb {
        "set-value" => bool_text(fm.controller_action(Verb::SetValue(rest.as_deref().unwrap_or("")), &k)?).into(),
        "activate" => bool_text(fm.controller_action(Verb::Activate, &k)?).into(),
        "set-index" => bool_text(fm.controller_action(Verb::SetIndex(rest.as_deref().unwrap_or("0").trim().parse().unwrap_or(0)), &k)?).into(),
        "activate-label" => bool_text(fm.activate_label(&joined(key, rest))?).into(),
        "dispatch" => bool_text(fm.form_model_dispatch(&k, rest.as_deref().filter(|r| *r != "-"))?).into(),
        "write" => match fm.form_model_set_value(rest.as_deref().unwrap_or(""), &k)? {
            Some(r) => r.to_string(),
            None => "ignored-readonly".into(),
        },
        "perform" => {
            let text = joined(key, rest);
            let pairs: Vec<(String, String)> = text.split(' ').filter_map(|w| w.split_once('=').map(|(a, b)| (a.to_string(), b.to_string()))).collect();
            fm.with_perform(|fm| {
                for (b, v) in &pairs {
                    let n = fm.bind_nodes_in(b, None)?.first().copied().ok_or_else(|| Halt::Error(format!("no node for {b}")))?;
                    fm.write_value(n, v)?;
                }
                Ok(())
            })?;
            "done".into()
        }
        "perform-at" => {
            let n = first_node(fm, &k)?.ok_or_else(|| Halt::Error(format!("no node for {k}")))?;
            fm.with_perform(|fm| fm.write_value(n, rest.as_deref().unwrap_or("")))?;
            "done".into()
        }
        "eval" => {
            let v = fm.form_model_eval(&format!("string({})", joined(key, rest)))?;
            esc(&match v.first() {
                Some(XItem::Atom(a)) => a.string_value(),
                _ => String::new(),
            })
        }
        "state" => match first_node(fm, &joined(key, rest))? {
            None => "-".into(),
            Some(n) => {
                let s = fm.node_state(n)?;
                format!("relevant={} readonly={} required={} valid={} validity={}", bool_text(s.relevant), bool_text(s.readonly), bool_text(s.required), bool_text(s.valid), s.validity.name())
            }
        },
        "validate" => fm.validate()?.into_iter().map(|(b, k)| format!("{}:{k}", b.unwrap_or_else(|| "NIL".into()))).collect::<Vec<_>>().join(" "),
        "value" => esc(&fm.form_model_value(&k)?.unwrap_or_else(|| "-".into())),
        "frame" => match producer {
            Some(p) => p.next_frame(fm)?,
            None => {
                let (p, text) = SceneProducer::first_frame(fm)?;
                *producer = Some(p);
                text
            }
        },
        _ => return Err(Halt::Error(format!("unknown step {verb}"))),
    })
}

/// The generation a SCRIPT asks its form be read under: XPath 4.0 when its
/// first line (comments and blank lines dropped) is `language 4.0', else
/// 3.1 (cl plan-0342).
pub fn script_language(script: &str) -> Generation {
    match script.lines().find(|l| !l.is_empty() && !l.starts_with('#')) {
        Some("language 4.0") => Generation::Xpath40,
        _ => Generation::Xpath31,
    }
}

/// The step lines of a SCRIPT: comments and blank lines dropped, the
/// `language' line and the form head (`form FILE', or `xf1 / xf3 MODELS'
/// and `body BODY') skipped.
pub fn script_steps(script: &str) -> Vec<String> {
    let lines: Vec<&str> = script.lines().filter(|l| !l.is_empty() && !l.starts_with('#')).skip_while(|l| l.starts_with("language ")).collect();
    let skip = match lines.first() {
        Some(l) if l.starts_with("form ") => 1,
        Some(_) => 2,
        None => 0,
    };
    lines.into_iter().skip(skip).map(str::to_string).collect()
}

/// The trace of SCRIPT's steps on the form SOURCE compiled to IR.
pub fn run_script(source: &str, ir: &str, script: &str) -> String {
    let mut out: Vec<String> = vec!["> init".into()];
    let mut seen = Seen { events: 0, messages: 0, batches: 0 };
    let options = HostOptions { language_version: script_language(script), ..HostOptions::default() };
    let fm: Option<FormModel> = match FormModel::new_with(source, ir, options) {
        Ok(fm) => {
            out.push("= ok".into());
            Some(fm)
        }
        Err((h, halted)) => {
            out.push(format!("= {}", outcome(&h)));
            match h {
                Halt::Fatal { .. } => halted.map(|b| *b),
                _ => None,
            }
        }
    };
    if let Some(fm) = &fm {
        deltas(fm, &mut seen, &mut out);
        let mut producer = None;
        for line in script_steps(script) {
            let (verb, key, rest) = split_step(&line);
            out.push(format!("> {}", esc(&line)));
            match run_step(fm, &mut producer, &verb, &key, &rest) {
                Ok(r) if verb == "frame" => out.push(format!("f {r}")),
                Ok(r) => out.push(format!("= {r}")),
                Err(h) => out.push(format!("= {}", outcome(&h))),
            }
            deltas(fm, &mut seen, &mut out);
        }
    }
    let mut s = out.join("\n");
    s.push('\n');
    s
}
