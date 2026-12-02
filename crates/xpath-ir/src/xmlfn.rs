//! fn:parse-xml, fn:parse-xml-fragment (F&O 3.1 §14.7.1-2) and
//! fn:analyze-string (§5.6.6): trees built into the evaluation's arena,
//! their base URI the static base URI. analyze-string's result is written
//! as markup in the fn namespace and parsed, as the CL engine builds it
//! (src/fn/json.lisp's analyze-string section), its groups nested by their
//! spans.

use crate::ctx::Cx;
use xdm::builder::Builder;
use xdm::rt::{Item, Seq};
use xdm::{Document, NodeKind, NodeRef, Visit, XdmError, XdmResult};

fn arena_doc<'d>(doc: std::rc::Rc<Document>, cx: &Cx<'_, 'd>) -> XdmResult<Seq<'d>> {
    let arena = cx.dynx().arena.ok_or_else(|| crate::plan::not_yet_error("environment", "a tree built without an arena"))?;
    Ok(vec![Item::Node(arena.alloc(doc).root_ref())])
}

fn base(cx: &Cx<'_, '_>) -> Option<String> {
    cx.dynx().base.borrow().clone()
}

/// The quoted system identifiers in TEXT: SYSTEM 'x' or SYSTEM "x".
fn system_identifiers(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(at) = rest.find("SYSTEM") {
        rest = &rest[at + 6..];
        let t = rest.trim_start();
        if let Some(q) = t.chars().next().filter(|c| *c == '\'' || *c == '"') {
            if let Some(end) = t[1..].find(q) {
                out.push(&t[1..1 + end]);
            }
        }
    }
    out
}

/// The export's files the system identifiers in TEXT name, resolved
/// against BASE, by the path the kernel's DTD reader asks for (a `file:`
/// URI's path): a DTD's external entities are read from the corpus as the
/// CL engine reads them, and here from the export (parse-xml-010).
fn supplied_files(text: &str, base: &str, cx: &Cx<'_, '_>) -> std::collections::HashMap<std::path::PathBuf, String> {
    let mut files = std::collections::HashMap::new();
    let Some(docs) = cx.dynx().docs else { return files };
    for id in system_identifiers(text) {
        let abs = xdm::rt::resolve_reference(id, base);
        let (Some(path), Some(on_disk)) = (docs.path_of(&abs), abs.strip_prefix("file://")) else { continue };
        if let Some(t) = docs.bytes(&path).and_then(crate::ctx::decode_text) {
            files.insert(std::path::PathBuf::from(on_disk), t);
        }
    }
    files
}

/// fn:parse-xml: FODC0006 for text that is not a well-formed document; a
/// named refusal of the DTD's door keeps its own code — FODC0016 for an
/// external identifier the host did not supply, FODC0002 for a relative one
/// with no base ([`xdm::dtd::named_refusal`]) — as the CL engine's
/// fn:parse-xml raises them (cl plan-0472, decision 757: both were
/// FODC0006 here).
pub fn parse_xml<'d>(text: &str, cx: &Cx<'_, 'd>) -> XdmResult<Seq<'d>> {
    let parsed = match base(cx) {
        Some(b) => xdm::dtd::with_supplied_files(supplied_files(text, &b, cx), || Document::parse_at(text, &b)),
        None => Document::parse(text),
    };
    let doc = parsed.map_err(|e| {
        crate::ctx::unless_quota(e, |e| {
            if xdm::dtd::named_refusal(&e) {
                return XdmError::new(&e.code, format!("fn:parse-xml: {}", e.message));
            }
            // an external entity the text declares, which the CL engine read
            // from the corpus and the export does not carry (parse-xml-010)
            let external = e.message.contains("unrecognized entity") && text.contains("SYSTEM");
            XdmError::new("FODC0006", format!("fn:parse-xml: {}{}", e.message, if external { format!(" {}", crate::docs::NOT_EXPORTED) } else { String::new() }))
        })
    })?;
    // a well-formed document has one element
    if doc.root_ref().children().filter(|c| c.kind() == NodeKind::Element).count() != 1
        || doc.root_ref().children().any(|c| c.kind() == NodeKind::Text && !c.string_value().trim().is_empty())
    {
        return Err(XdmError::new("FODC0006", "fn:parse-xml: not a document with one root element"));
    }
    arena_doc(doc, cx)
}

/// The parsed tree's depth on the kernel's worklist, not the stack (cl
/// plan-0637: the recursion died at 24,778 nested elements natively).
fn copy(n: NodeRef<'_>, b: &mut Builder) {
    let _ = n.walk::<std::convert::Infallible>(|v| {
        Ok(match v {
            Visit::Enter(n) => match n.kind() {
                NodeKind::Element => {
                    b.start_element(n.name().expect("an element has a name").clone());
                    for (p, u) in n.namespace_declarations() {
                        b.namespace(p, u);
                    }
                    for a in n.attributes() {
                        b.attribute(a.name().expect("named").clone(), &a.string_value());
                    }
                    true
                }
                NodeKind::Text => {
                    b.text(&n.string_value());
                    false
                }
                NodeKind::Comment => {
                    b.comment(&n.string_value());
                    false
                }
                NodeKind::ProcessingInstruction => {
                    b.processing_instruction(n.name().map(|q| q.local.as_ref()).unwrap_or(""), &n.string_value());
                    false
                }
                _ => false,
            },
            Visit::Leave(n) => {
                if n.kind() == NodeKind::Element {
                    b.end_element();
                }
                false
            }
        })
    });
}

/// fn:parse-xml-fragment: an external general parsed entity — a text
/// declaration (with its encoding) allowed first, no DOCTYPE — its content
/// a document node's children; FODC0006 otherwise.
pub fn parse_xml_fragment<'d>(text: &str, cx: &Cx<'_, 'd>) -> XdmResult<Seq<'d>> {
    let bad = |why: String| XdmError::new("FODC0006", format!("fn:parse-xml-fragment: {why}"));
    let body = match text.strip_prefix("<?xml") {
        Some(rest) if rest.starts_with([' ', '\t', '\n', '\r']) => {
            let end = rest.find("?>").ok_or_else(|| bad("an unterminated text declaration".into()))?;
            let decl = &rest[..end];
            if !decl.contains("encoding") || decl.contains("standalone") {
                return Err(bad("a text declaration names its encoding and nothing standalone".into()));
            }
            &rest[end + 2..]
        }
        _ => text,
    };
    if body.contains("<!DOCTYPE") {
        return Err(bad("a fragment has no DOCTYPE".into()));
    }
    // the wrapped copy of the text asked for before it is made (cl plan-0469)
    cx.dynx().meter.ask(body.len() + 64, "fn:parse-xml-fragment")?;
    let mut text = String::with_capacity(body.len() + 64);
    text.push_str("<qt3-fragment-wrapper>");
    text.push_str(body);
    text.push_str("</qt3-fragment-wrapper>");
    let wrapped = Document::parse(&text).map_err(|e| crate::ctx::unless_quota(e, |e| bad(e.message)))?;
    let w = wrapped.root_ref().children().find(|c| c.kind() == NodeKind::Element).ok_or_else(|| bad("no content".into()))?;
    let mut b = Builder::new();
    if let Some(u) = base(cx) {
        b.set_base_uri(&u);
    }
    for c in w.children() {
        copy(c, &mut b);
    }
    b.check()?;
    arena_doc(b.finish(), cx)
}

fn esc(s: &str, out: &mut String) {
    for c in s.chars() {
        match c {
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '&' => out.push_str("&amp;"),
            '\r' => out.push_str("&#13;"),
            c => out.push(c),
        }
    }
}

/// Each capturing group's nearest capturing ancestor in PATTERN (0 for
/// none), by its parentheses: escapes and character classes skipped, a
/// `(?:` group not counted.
fn group_parents(pattern: &str) -> Vec<usize> {
    let c: Vec<char> = pattern.chars().collect();
    let mut parents = vec![0];
    let mut stack: Vec<Option<usize>> = Vec::new();
    let mut i = 0;
    let mut class = 0;
    while i < c.len() {
        match c[i] {
            '\\' => i += 1,
            '[' => class += 1,
            ']' if class > 0 => class -= 1,
            '(' if class == 0 => {
                if c.get(i + 1) == Some(&'?') {
                    stack.push(None);
                } else {
                    let parent = stack.iter().rev().flatten().next().copied().unwrap_or(0);
                    parents.push(parent);
                    stack.push(Some(parents.len() - 1));
                }
            }
            ')' if class == 0 => {
                stack.pop();
            }
            _ => {}
        }
        i += 1;
    }
    parents
}

fn is_ancestor(parents: &[usize], a: usize, mut g: usize) -> bool {
    while g != 0 {
        g = parents.get(g).copied().unwrap_or(0);
        if g == a {
            return true;
        }
    }
    false
}

/// fn:analyze-string: fn:analyze-string-result, its fn:match and
/// fn:non-match children, each match's participating groups as fn:group
/// elements nested by their spans; FORX0003 for a pattern that matches the
/// empty string.
pub fn analyze_string<'d>(input: &str, pattern: &str, flags: &str, cx: &Cx<'_, 'd>) -> XdmResult<Seq<'d>> {
    let c = xdm::regex::compile(pattern, flags)?;
    if c.is_match("")? {
        return Err(XdmError::new("FORX0003", format!("fn:analyze-string: \"{pattern}\" matches the empty string")));
    }
    let parents = group_parents(pattern);
    let mut out = String::from("<analyze-string-result xmlns=\"http://www.w3.org/2005/xpath-functions\">");
    let mut pos = 0;
    for m in c.matches_for(input, "fn:analyze-string")? {
        let (start, end) = m[0].expect("the whole match");
        // a segment's markup and text, asked for as each is found, its
        // groups' markup counted per group (cl plan-0458)
        cx.dynx().meter.ask(2 * (end - pos) + 48 + 32 * m.len(), "fn:analyze-string")?;
        xdm::metered::due("fn:analyze-string")?;
        if start > pos {
            out.push_str("<non-match>");
            esc(&input[pos..start], &mut out);
            out.push_str("</non-match>");
        }
        // the participating groups in pattern order, each opened inside
        // its nearest capturing ancestor (the pattern says which nest)
        out.push_str("<match>");
        let mut at = start;
        let mut stack: Vec<usize> = Vec::new();
        let close = |stack: &mut Vec<usize>, at: &mut usize, out: &mut String| {
            let g = stack.pop().expect("an open group");
            let (_, e) = m[g].expect("participating");
            if e > *at {
                esc(&input[*at..e], out);
                *at = e;
            }
            out.push_str("</group>");
        };
        for g in 1..m.len() {
            let Some((s, _)) = m[g] else { continue };
            while let Some(&top) = stack.last() {
                if is_ancestor(&parents, top, g) {
                    break;
                }
                close(&mut stack, &mut at, &mut out);
            }
            if s > at {
                esc(&input[at..s], &mut out);
                at = s;
            }
            out.push_str(&format!("<group nr=\"{g}\">"));
            stack.push(g);
        }
        while !stack.is_empty() {
            close(&mut stack, &mut at, &mut out);
        }
        if end > at {
            esc(&input[at..end], &mut out);
        }
        out.push_str("</match>");
        pos = end;
    }
    if pos < input.len() {
        out.push_str("<non-match>");
        esc(&input[pos..], &mut out);
        out.push_str("</non-match>");
    }
    out.push_str("</analyze-string-result>");
    let doc = match base(cx) {
        Some(b) => Document::parse_at(&out, &b)?,
        None => Document::parse(&out)?,
    };
    let arena = cx.dynx().arena.ok_or_else(|| crate::plan::not_yet_error("environment", "a tree built without an arena"))?;
    let root = arena.alloc(doc).root_ref();
    Ok(root.children().filter(|c| c.kind() == NodeKind::Element).map(Item::Node).collect())
}
