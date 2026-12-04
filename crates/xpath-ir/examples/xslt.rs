//! plan-0039: THE XSLT RUN — the runtime XSLT compiler over the W3C XSLT
//! 3.0 cases, compared byte for byte with the CL engine's answers, as
//! tools/ratchet.sh compares the AOT crate's:
//!
//!   XDM_CORPUS_ROOT=SUITE-ROOT cargo run --release -p weft-xpath-ir --example xslt -- ORACLE-DIR [--verdicts FILE] [--only SUBSTRING] [--set SET] [--aot docs/ratchet-cases.tsv] [--show]
//!
//! ORACLE-DIR defaults to $XSLT_ENGINE_ANSWERS; docs/frozen-inputs.tsv pins
//! the directory under that name (an `external' row, plan-0055 S3).
//!
//! ORACLE-DIR is what the engine-answers script wrote: manifest.tsv (case,
//! set, module, stylesheet, source, ok|error, inline|file, initial
//! template, and since cl plan-0601 the case's parameters and its initial
//! mode — a row of eight read as one with neither) and expected/MODULE.txt;
//! options.tsv, when there, what the run must match (`evaluate yes':
//! xsl:evaluate enabled, as CL's xslt30 driver enables it). Each case is compiled from its
//! stylesheet file, run over its source, its principal result serialized
//! with the output definition in force and a newline added (as the
//! engine-answers script and xslt-runner print it). SAME / DIFF compare
//! texts; ERR-SAME means both raised the same code (the oracle's answer
//! `CODE — message', its code read by [`oracle_code`]); ERR-CODE that both
//! raised, at different codes, or that the case's child died where the
//! oracle raised (cl plan-0637, decision 1077: a change of code is a change
//! of verdict); ERR-DIFF means one raised; NOTYET is a
//! raise of the compiler's own not-yet, counted apart (never agreement).
//! REFUSED is apart too (cl plan-0715): this port refused the stylesheet as a
//! non-schema-aware processor must (XTSE1650, XTSE1660), where the oracle, a
//! schema-aware engine, answered otherwise — with a result, or with an error
//! of its own validation's, which is not the same refusal and so is not
//! agreement either. Its detail names both codes, as an ERR-CODE's does
//! (the oracle's `(none)' where it answered), so the ratchet can hold a
//! refusal by name (cl plan-0688: docs/xslt-refusals.tsv).
//! With $XSLT_IN_PARTS a file's path, each result is serialized in parts too
//! (cl plan-0699, serfn::InParts), compared with the whole tree's text and
//! judged in its place, a line a result appended to the file.
//! With --aot, the totals are given again over the AOT crate's compiled
//! cases (H1).
//!
//! The directory names no host (plan-0070 S3): a stylesheet or file source
//! path is relative to the suite root, $XDM_CORPUS_ROOT (as tools/ratchet.sh
//! hands its runner), an inline source's to ORACLE-DIR, and an answer holds
//! [`CORPUS_ROOT_MARK`] where the engine printed the suite root. A directory
//! written before that, with absolute paths, still runs.

use std::collections::BTreeMap;
use std::sync::mpsc;
use std::time::Duration;
use xdm::arena::TreeArena;
use xdm::rt::Item;
use xdm::{Document, XdmError};
use weft_xpath_ir::ctx::{DocSource, Dyn};
use weft_xpath_ir::xslt::transform::{run, run_in_parts, streams_source, Invocation, Stream};
use weft_xpath_ir::xslt::{compile_text, Resources};

struct Fs;

fn path_of_uri(uri: &str) -> String {
    let p = uri.strip_prefix("file://").unwrap_or(uri);
    percent_decode(p)
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

impl Resources for Fs {
    fn read(&self, uri: &str) -> Option<Vec<u8>> {
        std::fs::read(path_of_uri(uri)).ok()
    }
}

impl DocSource for Fs {
    fn path_of(&self, uri: &str) -> Option<String> {
        let p = path_of_uri(uri);
        std::path::Path::new(&p).is_file().then_some(p)
    }
    fn bytes(&self, path: &str) -> Option<&[u8]> {
        // read once per evaluation (Dyn::loaded caches the document), kept
        // for the run's life
        std::fs::read(path).ok().map(|v| &*Box::leak(v.into_boxed_slice()))
    }
    fn uri_of(&self, path: &str) -> String {
        format!("file://{path}")
    }
}

static FS: Fs = Fs;

/// The causes of the notices the case's run gave (cl plan-0727).
static NOTICED: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());

/// A parameter a manifest row names (cl plan-0601 R2): its kind (`p' a
/// stylesheet parameter, `s' a static one, `t' an initial template's or
/// mode's, `u' a tunnel one), its name as the plan names it (`local', `Q{uri}local'), and the
/// XPath that yields its value with no context, as CL's driver evaluates it.
struct Param {
    kind: char,
    name: String,
    expr: String,
}

/// The manifest's parameters column: KIND US NAME US EXPRESSION each, RS
/// between; `-' none.
fn params_of(col: &str) -> Vec<Param> {
    if col == "-" {
        return Vec::new();
    }
    col.split('\u{1e}')
        .filter_map(|e| {
            let f: Vec<&str> = e.split('\u{1f}').collect();
            (f.len() == 3).then(|| Param { kind: f[0].chars().next().unwrap_or('p'), name: f[1].to_string(), expr: f[2].to_string() })
        })
        .collect()
}

/// EXPR's value with no context, by the run-time compiler itself: a
/// stylesheet whose one template is `xsl:sequence select=EXPR', called raw
/// in the case's arena.
fn value_of<'d>(expr: &str, arena: &'d TreeArena) -> Result<xdm::rt::Seq<'d>, XdmError> {
    let select = expr.replace('&', "&amp;").replace('<', "&lt;").replace('"', "&quot;");
    let text = format!(r#"<xsl:stylesheet xmlns:xsl="{}" xmlns:xs="http://www.w3.org/2001/XMLSchema" version="3.0"><xsl:template name="v"><xsl:sequence select="{select}"/></xsl:template></xsl:stylesheet>"#, weft_xpath_ir::xslt::XSL_NS);
    let sheet = compile_text(&text, "file:///parameter.xsl", &FS)?;
    let mut d = Dyn::empty();
    d.arena = Some(arena);
    d.docs = Some(&FS);
    Ok(run(&sheet, &d, Invocation { template: Some("v".to_string()), raw: true, ..Invocation::default() })?.raw)
}

/// One case: its result text (with the newline), or its error.
fn one(stylesheet: &str, source: &str, inline: bool, template: Option<&str>, params: &[Param], mode: Option<&str>, evaluate: bool) -> Result<String, XdmError> {
    let bytes = std::fs::read(stylesheet).map_err(|e| XdmError::new("FODC0002", e.to_string()))?;
    let text = weft_xpath_ir::xslt::compile::decode(&bytes).ok_or_else(|| XdmError::new("FODC0002", "the stylesheet is not text"))?;
    let base = format!("file://{stylesheet}");
    let arena = TreeArena::new();
    // the static parameters, given before compilation (XSLT 3.0 §9.5)
    let mut statics = Vec::new();
    for p in params.iter().filter(|p| p.kind == 's') {
        let v = value_of(&p.expr, &arena)?;
        let atoms = v.into_iter().map(|i| match i {
            Item::Atomic(a) => Ok(a),
            _ => Err(XdmError::new("XTTE0590", "a static parameter's value is not atomic")),
        });
        statics.push((p.name.clone(), atoms.collect::<Result<Vec<_>, _>>()?));
    }
    let sheet = weft_xpath_ir::xslt::compile::compile_text_with(&text, &base, &FS, &statics)?;
    let mut d = Dyn::empty();
    d.arena = Some(&arena);
    d.docs = Some(&FS);
    // xsl:evaluate as the oracle ran it (cl plan-0592 P4, plan-0601 R2)
    d.xsl.evaluate_enabled.set(evaluate);
    // cl plan-0699: with $XSLT_STREAM_SCOPE=1 a streamed evaluation lets its
    // trees go after every node
    if let Some(n) = std::env::var("XSLT_STREAM_SCOPE").ok().and_then(|n| n.parse().ok()) {
        d.xsl.scope_bytes.0.set(n);
    }
    // a source the initial mode streams is read as a stream (cl plan-0699)
    let streamed = source != "-" && !inline && template.is_none() && streams_source(&sheet, &d, mode).is_ok();
    let source_item = if source == "-" || streamed {
        None
    } else {
        let sb = std::fs::read(source).map_err(|e| XdmError::new("FODC0002", e.to_string()))?;
        let st = weft_xpath_ir::xslt::compile::decode(&sb).ok_or_else(|| XdmError::new("FODC0002", "the source is not text"))?;
        let doc = if inline { Document::parse(&st)? } else { Document::parse_at(&st, &format!("file://{source}"))? };
        let doc: &Document = arena.alloc(doc);
        let doc = weft_xpath_ir::xslt::transform::strip(&sheet, doc, &d);
        Some(Item::Node(doc.root_ref()))
    };
    // a collection URI that names a directory is its files, as the engine
    // reads one (its directory collections): each literal the stylesheet
    // passes to fn:collection, resolved against the stylesheet's directory
    let ss_dir = std::path::Path::new(stylesheet).parent().map(|p| p.to_path_buf()).unwrap_or_default();
    let mut rest = text.as_str();
    while let Some(k) = rest.find("collection(") {
        rest = &rest[k + 11..];
        let t = rest.trim_start();
        let Some(q) = t.chars().next().filter(|c| *c == '\'' || *c == '"') else { continue };
        let Some(end) = t[1..].find(q) else { continue };
        let lit = &t[1..1 + end];
        let dir = ss_dir.join(lit);
        if dir.is_dir() {
            let mut files: Vec<String> = std::fs::read_dir(&dir).map(|rd| rd.filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.is_file()).map(|p| p.to_string_lossy().to_string()).collect()).unwrap_or_default();
            files.sort();
            if !d.collections.borrow().iter().any(|(x, _)| x == lit) {
                d.collections.borrow_mut().push((lit.to_string(), Some(files)));
            }
        }
    }
    let template = template.map(|t| if t == "xsl:initial-template" { format!("Q{{{}}}initial-template", weft_xpath_ir::xslt::XSL_NS) } else { t.to_string() });
    let mut inv = Invocation { source: source_item, template, mode: mode.map(str::to_string), ..Invocation::default() };
    for p in params.iter().filter(|p| p.kind != 's') {
        let v = value_of(&p.expr, &arena)?;
        match p.kind {
            't' => inv.template_params.push((p.name.clone(), v)),
            'u' => inv.tunnel_params.push((p.name.clone(), v)),
            _ => inv.params.push((p.name.clone(), v)),
        }
    }
    let open = || std::fs::File::open(source).map(|f| Stream { input: Box::new(f), uri: format!("file://{source}") }).map_err(|e| XdmError::new("FODC0002", e.to_string()));
    if streamed {
        inv.stream = Some(open()?);
    }
    // cl plan-0699: with $XSLT_STREAM_PARTS, a stylesheet that streams is run
    // once more, its principal result written as it is made, and the two held
    // to one another
    if sheet.streams && std::env::var_os("XSLT_STREAM_PARTS").is_some() {
        let mut again = Dyn::empty();
        again.arena = Some(&arena);
        again.docs = Some(&FS);
        again.xsl.evaluate_enabled.set(evaluate);
        *again.collections.borrow_mut() = d.collections.borrow().clone();
        let inv2 = Invocation { source: inv.source.clone(), template: inv.template.clone(), mode: inv.mode.clone(), params: inv.params.clone(), template_params: inv.template_params.clone(), tunnel_params: inv.tunnel_params.clone(), stream: if streamed { Some(open()?) } else { None }, ..Invocation::default() };
        let text = std::rc::Rc::new(std::cell::RefCell::new((String::new(), 0)));
        let to = std::rc::Rc::clone(&text);
        xdm::rt::current_datetime_reset();
        let r = run_in_parts(&sheet, &again, inv2, true, move |t| {
            let mut to = to.borrow_mut();
            to.0.push_str(t);
            to.1 += 1;
            Ok(())
        });
        xdm::rt::current_datetime_reset();
        let whole = run(&sheet, &d, inv).and_then(|o| {
            let doc = o.tree.expect("a tree");
            if !o.secondary.is_empty() && !o.principal_written && doc.root_ref().children().next().is_none() {
                return Ok(String::new());
            }
            weft_xpath_ir::serfn::serialize_document_checked(&doc, &o.params)
        });
        let (text, parts) = text.borrow().clone();
        let same = match (&whole, &r) {
            (Ok(w), Ok(_)) => *w == text,
            (Err(a), Err(b)) => a.code == b.code,
            _ => false,
        };
        let row = format!("{}\t{parts}\t{}\t{}\n", if same { "SAME" } else { "DIFFERS" }, sheet.base.rsplit('/').next().unwrap_or(""), if same { String::new() } else { {
            let w = whole.as_ref().map_or_else(|e| e.code.clone(), Clone::clone);
            let at = w.chars().zip(text.chars()).take_while(|(a, b)| a == b).count();
            let near = |t: &str| t.chars().skip(at.saturating_sub(60)).take(160).collect::<String>();
            format!("from {at}: whole {:?} parts {:?} {:?}", near(&w), near(&text), r.as_ref().err().map(|e| &e.code))
        } });
        let _ = std::fs::OpenOptions::new().create(true).append(true).open(std::env::var("XSLT_STREAM_PARTS").unwrap_or_default()).and_then(|mut f| std::io::Write::write_all(&mut f, row.as_bytes()));
        return Err(XdmError::new("PARTS", "compared, not judged"));
    }
    xdm::rt::current_datetime_reset();
    let ran = run(&sheet, &d, inv);
    // cl plan-0699: what was read as a stream, a line a case that read one
    // to the file $XSLT_STREAMED names: the stylesheet, the documents, and
    // what was held and how deep
    if let Ok(log) = std::env::var("XSLT_STREAMED") {
        let st = d.xsl.streamed.borrow();
        if st.documents > 0 {
            let held: Vec<String> = st.held.iter().map(|(w, l)| format!("{w}@{l}")).collect();
            let row = format!("{}\t{}\t{}\t{}\n", std::env::args().skip_while(|a| a != "--one").skip(1).take(2).collect::<Vec<_>>().join("\t").rsplit('/').next().unwrap_or(""), sheet.base.rsplit('/').next().unwrap_or(""), st.documents, held.join(","));
            let _ = std::fs::OpenOptions::new().create(true).append(true).open(log).and_then(|mut f| std::io::Write::write_all(&mut f, row.as_bytes()));
        }
    }
    let mut out = ran?;
    // the oracle's answers are serialized by the declared method (the
    // unnamed xsl:output's, else xml): tools/xslt-engine-answers.lisp sets
    // the output definition's method declared, so XSLT 3.0 §26's default for an
    // html root is not the engine's answer here (cl plan-0628)
    if out.output_method_by_default {
        out.params.method = sheet.output.method.clone();
    }
    let doc = out.tree.expect("a tree");
    // cl plan-0699: the same result serialized in parts as it would be while
    // it is made, held to the whole tree's text and used in its place; one
    // line a result to the file $XSLT_IN_PARTS names
    if let Ok(log) = std::env::var("XSLT_IN_PARTS") {
        use weft_xpath_ir::serfn::{serialize_document_checked, serialize_rebuilt, InParts};
        let whole = serialize_document_checked(&doc, &out.params);
        let (mut text, mut parts) = (String::new(), 0);
        let r = serialize_rebuilt(&doc, &out.params, &mut |t| {
            text.push_str(t);
            parts += 1;
            Ok(())
        });
        let streams = InParts::new(out.params.clone(), false, |_: &str| Ok(())).streams();
        let same = match (&whole, &r) {
            (Ok(w), Ok(())) => *w == text,
            (Err(a), Err(b)) => a.code == b.code,
            _ => false,
        };
        let row = format!("{}\t{}\t{parts}\t{}\n", if same { "SAME" } else { "DIFFERS" }, if streams { "in-parts" } else { "held" }, out.params.method);
        let _ = std::fs::OpenOptions::new().create(true).append(true).open(log).and_then(|mut f| std::io::Write::write_all(&mut f, row.as_bytes()));
        r?;
        return Ok(format!("{text}\n"));
    }
    let text = weft_xpath_ir::serfn::serialize_document_checked(&doc, &out.params)?;
    let noticed = sheet.noticed(&out.notices);
    *NOTICED.lock().expect("the notices") = noticed.into_iter().map(|n| n.cause).collect::<Vec<_>>().join(" ");
    Ok(format!("{text}\n"))
}

/// What tools/xslt-engine-answers.lisp writes in an answer where the engine
/// printed the suite root (its *CORPUS-ROOT-MARK*).
const CORPUS_ROOT_MARK: &str = "{XDM_CORPUS_ROOT}";

/// The suite root, $XDM_CORPUS_ROOT without a trailing `/'.
fn corpus_root() -> String {
    std::env::var("XDM_CORPUS_ROOT").expect("the manifest's paths are relative to the suite root: set $XDM_CORPUS_ROOT").trim_end_matches('/').to_string()
}

/// A manifest path: as written when absolute, else under ROOT.
fn under(root: impl FnOnce() -> String, path: &str) -> String {
    if path == "-" || path.starts_with('/') {
        path.to_string()
    } else {
        format!("{}/{path}", root())
    }
}

/// The error code an oracle's error answer names: a bracketed lead
/// `[CODE] …' (fn:error's own, any QName: its local part), else the first
/// code-shaped word of its first line (four ASCII capitals and four digits
/// standing alone: `CODE — …', `CODE: …', `xsl:function …: CODE: …',
/// `… (err:CODE): …'), its prefix (`err:', a namespace's) dropped — the
/// local name an XdmError's code is (cl plan-0637). Empty when it names
/// none.
fn oracle_code(answer: &str) -> String {
    let line = answer.lines().next().unwrap_or("");
    if let Some(rest) = line.strip_prefix('[') {
        let w = rest.split(']').next().unwrap_or("");
        return w.rsplit([':', '}']).next().unwrap_or("").to_string();
    }
    let b = line.as_bytes();
    let alnum = |i: usize| b.get(i).is_some_and(|c| c.is_ascii_alphanumeric());
    for i in 0..b.len().saturating_sub(7) {
        if (i == 0 || !alnum(i - 1))
            && b[i..i + 4].iter().all(u8::is_ascii_uppercase)
            && b[i + 4..i + 8].iter().all(u8::is_ascii_digit)
            && !alnum(i + 8)
        {
            return line[i..i + 8].to_string();
        }
    }
    String::new()
}

/// An ERR-CODE row's detail: route A's code and the oracle's.
fn code_detail(got: &str, want: &str) -> String {
    format!("got {got}, the oracle's {}", if want.is_empty() { "(none)" } else { want })
}

/// The verdict of manifest row LINE against DIR's expected text.
fn judge(dir: &str, line: &str, seconds: u64) -> (String, String) {
    let f: Vec<&str> = line.split('\t').collect();
    let (module, stylesheet, source, status, origin, template, params, mode) = match f[..] {
        [_, _, m, s, src, st, o, t] => (m, s, src, st, o, t, "-", "-"),
        [_, _, m, s, src, st, o, t, p, md] => (m, s, src, st, o, t, p, md),
        _ => return ("NOTYET".into(), "a manifest row".into()),
    };
    let params = params_of(params);
    let mode = (mode != "-").then(|| mode.to_string());
    let evaluate = std::fs::read_to_string(format!("{dir}/options.tsv")).is_ok_and(|o| o.lines().any(|l| l == "evaluate\tyes"));
    let mut expected = std::fs::read_to_string(format!("{dir}/expected/{module}.txt")).unwrap_or_default();
    if expected.contains(CORPUS_ROOT_MARK) {
        expected = expected.replace(CORPUS_ROOT_MARK, &corpus_root());
    }
    let inline = origin == "inline";
    let (tx, rx) = mpsc::channel();
    let ss = under(corpus_root, stylesheet);
    let src = if inline { under(|| dir.trim_end_matches('/').to_string(), source) } else { under(corpus_root, source) };
    let tpl = template.to_string();
    std::thread::Builder::new()
        .stack_size(weft_xpath_ir::parse::STACK)
        .spawn(move || {
            let r = std::panic::catch_unwind(|| one(&ss, &src, inline, (tpl != "-").then_some(tpl.as_str()), &params, mode.as_deref(), evaluate).map_err(|e| (e.code, e.message)));
            let _ = tx.send(r.unwrap_or_else(|p| {
                let m = p.downcast_ref::<String>().cloned().or_else(|| p.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default();
                Err(("PANIC".to_string(), m))
            }));
        })
        .expect("a case thread");
    let got = rx.recv_timeout(Duration::from_secs(seconds)).unwrap_or_else(|_| Err(("TIMEOUT".to_string(), "the case did not finish".to_string()))).map_err(|(c, m)| XdmError::new(&c, m));
    let (v, detail) = match (status, &got) {
        (_, Err(e)) if e.code == weft_xpath_ir::plan::NOT_YET => ("NOTYET", e.message.clone()),
        (_, Err(e)) if matches!(e.code.as_str(), "XTSE1650" | "XTSE1660") && !(status == "error" && e.code == oracle_code(&expected)) => ("REFUSED", code_detail(&e.code, &if status == "error" { oracle_code(&expected) } else { String::new() })),
        ("ok", Ok(t)) if *t == expected => ("SAME", String::new()),
        ("ok", Ok(t)) => ("DIFF", format!("got {:?} expected {:?}", t.chars().take(400).collect::<String>(), expected.chars().take(400).collect::<String>())),
        ("error", Err(e)) if e.code == oracle_code(&expected) => ("ERR-SAME", e.code.clone()),
        ("error", Err(e)) => ("ERR-CODE", code_detail(&e.code, &oracle_code(&expected))),
        (_, Err(e)) => ("ERR-DIFF", format!("{} {}", e.code, e.message.chars().take(300).collect::<String>())),
        (_, Ok(t)) => ("ERR-DIFF", format!("the engine raised; got {:?}", t.chars().take(200).collect::<String>())),
    };
    (v.to_string(), detail.replace(['\t', '\n'], " "))
}

/// Case I of DIR's manifest in a child process of its own, with a memory
/// limit and a time limit: its (verdict, detail).
fn run_child(me: &std::path::Path, dir: &str, i: usize, seconds: u64, manifest: &str) -> (String, String, String) {
    let cmd = format!("ulimit -v 4000000; exec {} --one {} {} --seconds {}", me.display(), dir, i, seconds);
    let mut child = std::process::Command::new("sh").arg("-c").arg(cmd).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::null()).spawn().expect("a child");
    let deadline = std::time::Instant::now() + Duration::from_secs(seconds + 10);
    let status = loop {
        if let Some(st) = child.try_wait().expect("a child's status") {
            break Some(st);
        }
        if std::time::Instant::now() > deadline {
            let _ = child.kill();
            let _ = child.wait();
            break None;
        }
        std::thread::sleep(Duration::from_millis(5));
    };
    let mut out = String::new();
    if let Some(mut o) = child.stdout.take() {
        use std::io::Read;
        let _ = o.read_to_string(&mut out);
    }
    // a result's notices, after the verdict's detail (cl plan-0727)
    let (out, noticed) = out.trim_end_matches('\n').rsplit_once('\u{1f}').map_or((out.trim_end_matches('\n').to_string(), String::new()), |(o, n)| (o.to_string(), n.to_string()));
    let (v, d) = match (status, out.split_once('\t')) {
        (Some(_), Some((v, d))) => (v.to_string(), d.to_string()),
        (Some(st), None) => ("ERR-DIFF".to_string(), format!("the child died: {st}")),
        (None, _) => ("ERR-DIFF".to_string(), "TIMEOUT the child was killed".to_string()),
    };
    // a child that died where the engine raised is still both
    // raising, at no code of its own (cl plan-0637)
    let died_raising = v == "ERR-DIFF" && d.starts_with("the child died") && manifest.lines().nth(i).is_some_and(|l| l.split('\t').nth(5) == Some("error"));
    let (v, d) = if died_raising {
        let module = manifest.lines().nth(i).and_then(|l| l.split('\t').nth(2)).unwrap_or("");
        let answer = std::fs::read_to_string(format!("{dir}/expected/{module}.txt")).unwrap_or_default();
        ("ERR-CODE".to_string(), code_detail("DIED", &oracle_code(&answer)))
    } else {
        (v, d)
    };
    (v, d, noticed)
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    std::env::set_var("XDM_CURRENT_DATETIME", "2026-01-01T12:34:56Z");
    let opt = |k: &str| args.iter().position(|a| a == k).map(|i| args[i + 1].clone());
    let seconds: u64 = opt("--seconds").and_then(|s| s.parse().ok()).unwrap_or(20);
    // a child: one row, its verdict on stdout
    if let Some(i) = args.iter().position(|a| a == "--one") {
        std::panic::set_hook(Box::new(|_| {}));
        let dir = &args[i + 1];
        let n: usize = args[i + 2].parse().expect("a row number");
        let manifest = std::fs::read_to_string(format!("{dir}/manifest.tsv")).expect("the manifest");
        let line = manifest.lines().nth(n).expect("the row");
        let (v, d) = judge(dir, line, seconds);
        println!("{v}\t{d}\u{1f}{}", NOTICED.lock().expect("the notices"));
        std::process::exit(0);
    }
    // the directory defaults to $XSLT_ENGINE_ANSWERS, the name its frozen
    // row checks it under (docs/frozen-inputs.tsv, plan-0055 S3)
    let dir = &args
        .get(1)
        .filter(|a| !a.starts_with("--"))
        .cloned()
        .or_else(|| std::env::var("XSLT_ENGINE_ANSWERS").ok())
        .expect("usage: xslt ORACLE-DIR [--verdicts FILE] [--only S] [--set SET] [--aot TSV] [--show] [--jobs N], or $XSLT_ENGINE_ANSWERS");
    let only = opt("--only");
    let set_only = opt("--set");
    let show = args.iter().any(|a| a == "--show");
    let jobs: usize = opt("--jobs").and_then(|s| s.parse().ok()).unwrap_or(8);
    let manifest = std::fs::read_to_string(format!("{dir}/manifest.tsv")).expect("the manifest");
    if manifest.lines().any(|l| l.split('\t').nth(3).is_some_and(|p| !p.starts_with('/'))) && std::env::var_os("XDM_CORPUS_ROOT").is_none() {
        eprintln!("{dir}/manifest.tsv names its stylesheets relative to the suite root: set $XDM_CORPUS_ROOT");
        std::process::exit(2);
    }
    let aot: Option<std::collections::HashSet<(String, String)>> = opt("--aot").map(|p| {
        std::fs::read_to_string(p).expect("the AOT cases").lines().filter_map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            (f.len() >= 3 && f[2] == "compiled").then(|| (f[0].to_string(), f[1].to_string()))
        }).collect()
    });
    let rows: Vec<(usize, String, String)> = manifest
        .lines()
        .enumerate()
        .filter_map(|(i, l)| {
            let f: Vec<&str> = l.split('\t').collect();
            if f.len() < 8 || only.as_ref().is_some_and(|o| !f[0].contains(o.as_str())) || set_only.as_ref().is_some_and(|s| s != f[1]) {
                return None;
            }
            Some((i, f[1].to_string(), f[0].to_string()))
        })
        .collect();
    let me = std::env::current_exe().expect("this program");
    let started = std::time::Instant::now();
    // each case in a child process of its own, with a memory limit and a
    // time limit: a runaway case cannot take the run with it
    let next = std::sync::atomic::AtomicUsize::new(0);
    let results: std::sync::Mutex<Vec<(usize, String, String, String)>> = std::sync::Mutex::new(Vec::new());
    std::thread::scope(|s| {
        for _ in 0..jobs {
            s.spawn(|| loop {
                let k = next.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                let Some((i, _, _)) = rows.get(k) else { break };
                let (v, d, noticed) = run_child(&me, &dir, *i, seconds, &manifest);
                results.lock().expect("the results").push((*i, v, d, noticed));
            });
        }
    });
    let mut results = results.into_inner().expect("the results");
    results.sort_by_key(|r| r.0);
    // a case that timed out among JOBS others runs AGAIN, alone, before it
    // counts as a timeout, and that run is its verdict; its time is printed
    // (cl plan-0729 item 5: catalog-007 ran 19.8 s alone and timed out at
    // 20 s under four jobs)
    for r in results.iter_mut().filter(|r| r.2.starts_with("TIMEOUT")) {
        let t0 = std::time::Instant::now();
        let (v, d, noticed) = run_child(&me, &dir, r.0, seconds, &manifest);
        let case = manifest.lines().nth(r.0).and_then(|l| l.split('\t').next()).unwrap_or("");
        println!("re-run alone after a timeout: {case}: {v} in {:.1}s", t0.elapsed().as_secs_f64());
        r.1 = v;
        r.2 = d;
        r.3 = noticed;
    }
    let mut tally: BTreeMap<String, [usize; 7]> = BTreeMap::new();
    let mut total = [0usize; 7];
    let mut aot_total = [0usize; 7];
    let mut verdicts = String::new();
    let mut notyet: BTreeMap<String, usize> = BTreeMap::new();
    let mut notices = String::new();
    for ((_, set, case), (_, v, detail, noticed)) in rows.iter().zip(&results) {
        if !noticed.is_empty() {
            notices.push_str(&format!("{set}\t{case}\t{v}\t{noticed}\n"));
        }
        let k = ["SAME", "DIFF", "ERR-SAME", "ERR-DIFF", "NOTYET", "ERR-CODE", "REFUSED"].iter().position(|x| x == v).unwrap_or(3);
        tally.entry(set.clone()).or_default()[k] += 1;
        total[k] += 1;
        if k == 4 {
            *notyet.entry(detail.clone()).or_default() += 1;
        }
        if aot.as_ref().is_some_and(|a| a.contains(&(set.clone(), case.clone()))) {
            aot_total[k] += 1;
        }
        if show && k != 0 && k != 2 && k != 5 {
            println!("{set}/{case}: {v} {detail}");
        }
        verdicts.push_str(&format!("{set}\t{case}\t{v}\t{detail}\n"));
    }
    let n: usize = total.iter().sum();
    println!("{n} cases in {:.1}s: SAME {} DIFF {} ERR-SAME {} ERR-CODE {} ERR-DIFF {} NOTYET {} REFUSED {}; agree {} ({:.1}%), at the oracle's code {}", started.elapsed().as_secs_f64(), total[0], total[1], total[2], total[5], total[3], total[4], total[6], total[0] + total[2] + total[5], 100.0 * (total[0] + total[2] + total[5]) as f64 / n.max(1) as f64, total[0] + total[2]);
    if aot.is_some() {
        let m: usize = aot_total.iter().sum();
        println!("AOT's compiled cases ({m} in the manifest): SAME {} DIFF {} ERR-SAME {} ERR-CODE {} ERR-DIFF {} NOTYET {} REFUSED {}; agree {}", aot_total[0], aot_total[1], aot_total[2], aot_total[5], aot_total[3], aot_total[4], aot_total[6], aot_total[0] + aot_total[2] + aot_total[5]);
    }
    if args.iter().any(|a| a == "--sets") {
        println!("| set | cases | SAME | DIFF | ERR-SAME | ERR-CODE | ERR-DIFF | NOTYET | REFUSED |");
        for (s, t) in &tally {
            println!("| {s} | {} | {} | {} | {} | {} | {} | {} | {} |", t.iter().sum::<usize>(), t[0], t[1], t[2], t[5], t[3], t[4], t[6]);
        }
    }
    let mut ny: Vec<_> = notyet.into_iter().collect();
    ny.sort_by(|a, b| b.1.cmp(&a.1));
    for (k, c) in ny.iter().take(25) {
        println!("  notyet {c:5} {k}");
    }
    // every case whose result came with a conformance notice, and the causes
    if let Some(p) = opt("--notices") {
        std::fs::write(p, notices).expect("a writable notices file");
    }
    if let Some(p) = opt("--verdicts") {
        std::fs::write(p, verdicts).expect("a writable verdicts file");
    }
}
