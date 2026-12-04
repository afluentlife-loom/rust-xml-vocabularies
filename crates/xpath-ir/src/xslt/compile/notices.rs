//! The stylesheet's tree walked once against XSLT 3.0's element syntax
//! ([`element_syntax`], generated from the Recommendation) and the rules below
//! it. Two kinds of finding: a static error the specification requires, which
//! is raised where the compiler itself has met none (decision 1255; announced
//! alone until cl plan-0732), and a construct this processor is known to
//! evaluate wrongly, a notice (cl plan-0727, decision 1247), one a cause, at
//! the first place it is found.

use super::super::element_syntax::{Element, Model, ELEMENTS, ERROR_SECTIONS};
use super::super::notice::Notice;
use super::*;

type Node<'a> = NodeRef<'a>;

/// The attributes every XSLT element may have (XSLT 3.0 §3.4).
const STANDARD: &[&str] = &["default-collation", "default-mode", "default-validation", "exclude-result-prefixes", "expand-text", "extension-element-prefixes", "use-when", "version", "xpath-default-namespace"];
/// What a literal result element may have in the XSLT namespace besides them
/// (XSLT 3.0 §11.1).
const LITERAL: &[&str] = &["use-attribute-sets", "inherit-namespaces", "type", "validation"];
/// Elements whose select attribute excludes content, and the error.
const SELECT_OR_CONTENT: &[(&str, &str)] = &[
    ("attribute", "XTSE0840"),
    ("value-of", "XTSE0870"),
    ("processing-instruction", "XTSE0880"),
    ("namespace", "XTSE0910"),
    ("comment", "XTSE0940"),
    ("variable", "XTSE0620"),
    ("param", "XTSE0620"),
    ("with-param", "XTSE0620"),
    ("sort", "XTSE1015"),
    ("break", "XTSE3125"),
    ("on-completion", "XTSE3125"),
    ("catch", "XTSE3150"),
    ("sequence", "XTSE3185"),
    ("merge-key", "XTSE3200"),
    ("map-entry", "XTSE3280"),
];
/// The namespaces no component may be named in (XSLT 3.0 §5.1.3).
const RESERVED: &[&str] = &[
    XSL_NS,
    "http://www.w3.org/2005/xpath-functions",
    "http://www.w3.org/2005/xpath-functions/math",
    "http://www.w3.org/2005/xpath-functions/map",
    "http://www.w3.org/2005/xpath-functions/array",
    "http://www.w3.org/XML/1998/namespace",
    "http://www.w3.org/2001/XMLSchema",
    "http://www.w3.org/2001/XMLSchema-instance",
];

pub(super) fn element(local: &str) -> Option<&'static Element> {
    ELEMENTS.iter().find(|e| e.name == local)
}

/// A child as the content model sees it.
enum Token<'a> {
    X(&'a str),
    Other,
    Text,
}

/// Where in TOKENS the model can have read to from each place of AT.
fn read(m: &Model, tokens: &[Token<'_>], at: &[usize]) -> Vec<usize> {
    let mut out: Vec<usize> = Vec::new();
    let add = |out: &mut Vec<usize>, v: Vec<usize>| v.into_iter().for_each(|p| if !out.contains(&p) { out.push(p) });
    let one = |p: &usize, ok: &dyn Fn(&Token<'_>) -> bool| tokens.get(*p).filter(|t| ok(t)).map(|_| p + 1);
    match m {
        Model::Empty => out = at.to_vec(),
        Model::Any => out = (at.iter().min().copied().unwrap_or(0)..=tokens.len()).collect(),
        Model::X(n) => out = at.iter().filter_map(|p| one(p, &|t| matches!(t, Token::X(x) if x == n))).collect(),
        Model::Text => {
            out = at.to_vec();
            out.extend(at.iter().filter_map(|p| one(p, &|t| matches!(t, Token::Text))));
        }
        // a sequence constructor: instructions, text, literal result elements;
        // xsl:fallback is allowed where an instruction is by forwards
        // compatibility alone (§3.10), and is its parent model's here
        Model::Sc => {
            for p in at {
                let mut p = *p;
                add(&mut out, vec![p]);
                while tokens.get(p).is_some_and(|t| match t {
                    Token::X(n) => *n == "variable" || element(n).is_some_and(|e| e.instruction),
                    _ => true,
                }) {
                    p += 1;
                    add(&mut out, vec![p]);
                }
            }
        }
        Model::Declarations => {
            for p in at {
                let mut p = *p;
                add(&mut out, vec![p]);
                while tokens.get(p).is_some_and(|t| match t {
                    Token::X(n) => element(n).is_some_and(|e| e.declaration),
                    Token::Other => true,
                    Token::Text => false,
                }) {
                    p += 1;
                    add(&mut out, vec![p]);
                }
            }
        }
        Model::Opt(x) => {
            out = at.to_vec();
            add(&mut out, read(x, tokens, at));
        }
        Model::Star(x) | Model::Plus(x) => {
            let mut now = read(x, tokens, at);
            if matches!(m, Model::Star(_)) {
                out = at.to_vec();
            }
            while !now.is_empty() {
                let next: Vec<usize> = now.iter().copied().filter(|p| !out.contains(p)).collect();
                add(&mut out, now);
                now = read(x, tokens, &next);
                if next.is_empty() {
                    break;
                }
            }
        }
        Model::Seq(xs) => {
            out = at.to_vec();
            for x in *xs {
                out = read(x, tokens, &out);
            }
        }
        Model::Alt(xs) => xs.iter().for_each(|x| add(&mut out, read(x, tokens, at))),
    }
    out
}

/// Is URI a collation this processor has?
fn known(uri: &str) -> bool {
    uri == CODEPOINT || xdm::collation::parse_uri(uri).is_ok_and(|c| c.is_some())
}

fn blank(t: &str) -> bool {
    t.chars().all(|c| matches!(c, ' ' | '\t' | '\n' | '\r'))
}

/// What the walk found: the notices, the run-time causes' constructs, and the
/// static errors, in the order it met them.
#[derive(Default)]
pub(super) struct Found {
    pub notices: Vec<Notice>,
    pub sites: Vec<(u64, String)>,
    pub errors: Vec<XdmError>,
}

struct Walk<'c, 'a> {
    c: &'c C<'a>,
    found: Found,
    base: String,
}

impl<'a> C<'a> {
    /// What is found in the modules loaded.
    pub(super) fn notices(&self, roots: &[(Node<'a>, String)], decls: &[(Node<'a>, usize)]) -> Found {
        let mut w = Walk { c: self, found: Found::default(), base: String::new() };
        for (root, base) in roots {
            w.base.clone_from(base);
            if xsl_local(*root).is_some() || w.forwards(*root) {
                w.visit(*root);
            } else {
                w.literal(*root);
                w.children(*root);
            }
        }
        w.package(roots, decls);
        w.found
    }
}

impl<'a> Walk<'_, 'a> {
    /// N's place: its module's URI and its path, positions among its like.
    fn at(&self, n: Node<'a>) -> String {
        let mut path = String::new();
        let mut c = Some(n);
        while let Some(e) = c.filter(|e| e.kind() == NodeKind::Element) {
            let like = |o: &Node<'a>| o.kind() == NodeKind::Element && o.name() == e.name();
            let k = e.parent().map_or(1, |p| p.children().filter(like).take_while(|o| !o.is_same(&e)).count() + 1);
            let name = e.name().map(|q| q.prefix.as_deref().map_or_else(|| q.local.to_string(), |p| format!("{p}:{}", q.local))).unwrap_or_default();
            path = if e.parent().is_none_or(|p| p.kind() != NodeKind::Element) { format!("/{name}{path}") } else { format!("/{name}[{k}]{path}") };
            c = e.parent();
        }
        format!("{}#{path}", self.base)
    }

    fn note(&mut self, cause: &str, spec: &str, n: Node<'a>, what: String) {
        if !self.found.notices.iter().any(|f| f.cause == cause) {
            let location = self.at(n);
            self.found.notices.push(Notice { cause: cause.into(), spec: spec.into(), location, what });
        }
    }

    /// A static error the specification requires.
    fn owed(&mut self, code: &str, n: Node<'a>, what: String) {
        let spec = ERROR_SECTIONS.iter().find(|(c, _)| *c == code).map_or_else(|| "XSLT 3.0 \u{a7}2.14".to_string(), |(_, s)| format!("XSLT 3.0 \u{a7}{}", s.split(' ').next().unwrap_or_default()));
        let at = self.at(n);
        self.found.errors.push(static_err(code, format!("{what} ({spec}), at {at}")));
    }

    fn version(&self, n: Node<'a>) -> f64 {
        inherited(n, "version").and_then(|v| v.trim().parse().ok()).unwrap_or(3.0)
    }

    /// Forwards-compatible processing is on at N (XSLT 3.0 §3.10).
    fn forwards(&self, n: Node<'a>) -> bool {
        self.version(n) > 3.0
    }

    fn kept(&self, n: Node<'a>) -> bool {
        n.kind() != NodeKind::Element || self.c.use_when(n).unwrap_or(true)
    }

    /// Attribute LOCAL, its shadow attribute's value where it has one (asked
    /// for only where N has a shadow attribute at all).
    fn attr(&self, n: Node<'a>, local: &str) -> Option<String> {
        if n.attributes().any(|a| a.name().is_some_and(|q| q.local.starts_with('_'))) {
            return self.c.attr(n, local).ok().flatten();
        }
        plain_attr(n, local).map(str::to_string)
    }

    fn yes(&self, n: Node<'a>, local: &str) -> bool {
        self.attr(n, local).is_some_and(|v| matches!(v.trim(), "yes" | "true" | "1"))
    }

    /// N's children the compiler reads: elements use-when keeps, and text that
    /// is not stripped, adjacent text nodes as one.
    fn content(&self, n: Node<'a>) -> Vec<Node<'a>> {
        let blanks = n.children().any(|k| k.kind() == NodeKind::Text && blank(k.value().unwrap_or_default()));
        let preserve = blanks && {
            let mut c = Some(n);
            let mut p = false;
            while let Some(e) = c {
                if let Some(v) = e.attributes().find(|a| a.name().is_some_and(|q| &*q.local == "space" && q.namespace.as_deref() == Some(crate::plan::XML_NS))).and_then(|a| a.value()) {
                    p = v == "preserve";
                    break;
                }
                c = e.parent();
            }
            p
        };
        n.children()
            .filter(|k| match k.kind() {
                NodeKind::Element => self.kept(*k),
                NodeKind::Text => !blank(k.value().unwrap_or_default()) || is_xsl(n, "text") || preserve && xsl_local(n).is_none_or(|l| element(l).is_some_and(|e| matches!(e.content, Model::Sc))),
                _ => false,
            })
            .collect()
    }

    fn children(&mut self, n: Node<'a>) {
        // an extension instruction's children are its own, its fallbacks apart
        let own = xsl_local(n).is_none() && self.extension(n);
        for k in n.children().filter(|k| k.kind() == NodeKind::Element) {
            if self.kept(k) && (!own || is_xsl(k, "fallback")) {
                self.visit(k);
            }
        }
    }

    fn extension(&self, n: Node<'a>) -> bool {
        let Some(uri) = n.name().and_then(|q| q.namespace.clone()) else { return false };
        let mut c = Some(n);
        while let Some(e) = c.filter(|e| e.kind() == NodeKind::Element) {
            if let Some(v) = std_attr(e, "extension-element-prefixes") {
                let ns = namespaces(e);
                if v.split_whitespace().any(|p| ns.iter().any(|(q, u)| (p == q || p == "#default" && q.is_empty()) && **u == *uri)) {
                    return true;
                }
            }
            c = e.parent();
        }
        false
    }

    fn visit(&mut self, n: Node<'a>) {
        self.show(n);
        let kids = self.content(n);
        let Some(local) = xsl_local(n) else {
            self.empties(n, &kids);
            self.literal(n);
            return self.children(n);
        };
        let Some(e) = element(local) else {
            if !self.forwards(n) {
                self.owed("XTSE0010", n, format!("xsl:{local} is no XSLT element"));
            }
            return;
        };
        // the version itself is read before it can ask for leniency
        if let Some(v) = plain_attr(n, "version").filter(|v| self.forwards(n) && v.contains(['e', 'E', '\''])) {
            self.owed("XTSE0110", n, format!("version=\"{v}\" is no decimal"));
        }
        if !self.forwards(n) {
            self.syntax(n, local, e, &kids);
        }
        self.rules(n, local, &kids);
        self.empties(n, &kids);
        self.known(n, local);
        if matches!(local, "stylesheet" | "transform" | "package") {
            for k in n.children().filter(|k| xsl_local(*k).is_some()) {
                if self.kept(k) {
                    self.visit(k);
                }
            }
        } else {
            self.children(n);
        }
    }

    /// The run-time causes whose construct N's own text shows.
    fn show(&mut self, n: Node<'a>) {
        let name = xsl_local(n);
        let calls = n.attributes().any(|a| a.value().unwrap_or_default().contains('(')) || n.children().any(|t| t.kind() == NodeKind::Text && t.value().unwrap_or_default().contains('{'));
        for cause in xdm::notice::CAUSES {
            if cause.shown_by.is_empty() || self.found.sites.iter().any(|(b, _)| *b == cause.bit) {
                continue;
            }
            let here = cause.shown_by.iter().any(|s| {
                if let Some(l) = s.strip_prefix("xsl:") {
                    name == Some(l)
                } else if s.ends_with('(') || s.ends_with('-') {
                    calls && n.attributes().any(|a| a.value().unwrap_or_default().contains(s)) || n.children().any(|t| t.kind() == NodeKind::Text && t.value().unwrap_or_default().contains(s))
                } else {
                    n.attributes().any(|a| a.name().is_some_and(|q| q.local.trim_start_matches('_') == *s))
                }
            });
            if here {
                let at = self.at(n);
                self.found.sites.push((cause.bit, at));
            }
        }
    }

    fn literal(&mut self, n: Node<'a>) {
        if self.forwards(n) {
            return;
        }
        for a in n.attributes() {
            let Some(q) = a.name() else { continue };
            if q.namespace.as_deref() == Some(XSL_NS) && !STANDARD.contains(&&*q.local) && !LITERAL.contains(&&*q.local) {
                self.owed("XTSE0805", n, format!("xsl:{} is no attribute XSLT gives a literal result element", q.local));
            }
        }
        self.standard(n);
    }

    /// The standard attributes' own rules, on any element.
    fn standard(&mut self, n: Node<'a>) {
        if let Some(v) = std_attr(n, "version") {
            let t = v.trim().trim_start_matches(['+', '-']);
            if t.is_empty() || !t.chars().all(|c| c.is_ascii_digit() || c == '.') || t.matches('.').count() > 1 || t == "." {
                self.owed("XTSE0110", n, format!("version=\"{v}\" is no decimal"));
            }
        }
        if let Some(v) = std_attr(n, "expand-text").filter(|v| !matches!(v.trim(), "yes" | "no" | "true" | "false" | "1" | "0")) {
            self.owed("XTSE0020", n, format!("expand-text=\"{v}\" is neither yes nor no"));
        }
        if let Some(v) = std_attr(n, "extension-element-prefixes") {
            let ns = namespaces(n);
            for p in v.split_whitespace() {
                if ns.iter().any(|(q, u)| (p == q || p == "#default" && q.is_empty()) && RESERVED.contains(&u.as_str())) {
                    self.owed("XTSE0085", n, format!("extension-element-prefixes names {p}, bound to a reserved namespace"));
                }
            }
        }
        if std_attr(n, "exclude-result-prefixes").is_some_and(|v| v.split_whitespace().any(|p| p == "#default")) && !namespaces(n).iter().any(|(p, _)| p.is_empty()) {
            self.owed("XTSE0809", n, "exclude-result-prefixes names #default where there is no default namespace".into());
        }
        if let Some(v) = std_attr(n, "default-collation") {
            if !v.split_whitespace().any(|u| known(u)) {
                self.owed("XTSE0125", n, format!("default-collation=\"{v}\" names no collation known here"));
            }
        }
    }

    /// The element's own syntax: its attributes, their values, its content.
    fn syntax(&mut self, n: Node<'a>, local: &str, e: &Element, kids: &[Node<'a>]) {
        self.standard(n);
        for a in n.attributes() {
            let Some(q) = a.name() else { continue };
            let name = q.local.strip_prefix('_').filter(|_| q.namespace.is_none()).unwrap_or(&q.local);
            match q.namespace.as_deref() {
                Some(XSL_NS) => self.owed("XTSE0090", n, format!("an attribute in the XSLT namespace, {}, on xsl:{local}", q.local)),
                Some(_) => {}
                None if STANDARD.contains(&name) || e.attributes.iter().any(|x| x.name == name) || local == "function" && name == "override" => {}
                None => self.owed("XTSE0090", n, format!("the attribute {name} on xsl:{local}")),
            }
        }
        let given = n.attributes().next().is_some();
        for x in e.attributes.iter().filter(|x| given && !x.values.is_empty() || x.required) {
            match self.attr(n, x.name) {
                None if x.required && !(local == "package" && x.name == "version") => self.owed("XTSE0010", n, format!("xsl:{local} without its {} attribute", x.name)),
                Some(v) if !x.values.is_empty() && !(x.template && v.contains('{')) && x.name != "streamability" && !x.values.contains(&v.trim()) => {
                    self.owed("XTSE0020", n, format!("{}=\"{v}\" on xsl:{local} is no value it permits", x.name));
                }
                _ => {}
            }
        }
        let has = !kids.is_empty();
        if matches!(e.content, Model::Empty) {
            let kept = n.attributes().any(|a| a.name().is_some_and(|q| &*q.local == "space") && a.value() == Some("preserve"));
            if has || n.children().any(|k| k.kind() == NodeKind::Text && (kept || !blank(k.value().unwrap_or_default()))) {
                self.owed("XTSE0260", n, format!("xsl:{local} is required to be empty"));
            }
            return;
        }
        if matches!(local, "stylesheet" | "transform" | "package") {
            if kids.iter().any(|k| k.kind() == NodeKind::Text) {
                self.owed("XTSE0120", n, format!("text in xsl:{local}"));
            }
            return;
        }
        if let Some((_, code)) = SELECT_OR_CONTENT.iter().find(|(l, _)| *l == local) {
            if has && self.attr(n, "select").is_some() && kids.iter().any(|k| !is_xsl(*k, "fallback")) {
                return self.owed(code, n, format!("xsl:{local} with a select attribute and content"));
            }
        }
        // a key with use and content: the rule below names it (XTSE1205)
        if local == "key" && has && self.attr(n, "use").is_some() {
            return;
        }
        let tokens: Vec<Token<'a>> = kids
            .iter()
            .filter(|k| !(is_xsl(**k, "fallback") && matches!(e.content, Model::Sc)))
            .map(|k| match (k.kind(), xsl_local(*k)) {
                (NodeKind::Text, _) => Token::Text,
                (_, Some(_)) if self.forwards(*k) => Token::Other,
                (_, Some(l)) => Token::X(l),
                _ => Token::Other,
            })
            .collect();
        if !read(&e.content, &tokens, &[0]).contains(&tokens.len()) {
            let late = kids.iter().position(|k| is_xsl(*k, "on-completion")).is_some_and(|i| kids[..i].iter().any(|k| !is_xsl(*k, "param")));
            self.owed(
                "XTSE0010",
                n,
                match local {
                    "iterate" if late => "xsl:iterate: xsl:on-completion after the body (the XSLT 3.0 drafts' place); it follows the xsl:params and precedes the body, once".to_string(),
                    _ => format!("the content of xsl:{local} is not what its syntax permits"),
                },
            );
        }
    }

    /// The rules the element syntax does not state.
    fn rules(&mut self, n: Node<'a>, local: &str, kids: &[Node<'a>]) {
        let has = |w: &Self, a: &str| w.attr(n, a).is_some();
        let of = |l: &'static str| kids.iter().copied().filter(move |k| is_xsl(*k, l));
        if matches!(local, "template" | "function" | "attribute-set" | "mode" | "key" | "decimal-format" | "character-map" | "output" | "accumulator") || matches!(local, "variable" | "param") {
            if let Some((u, l)) = self.attr(n, "name").filter(|v| v.contains([':', '{'])).and_then(|v| resolve_qname(n, &v, false).ok()) {
                if RESERVED.contains(&u.as_str()) && !(local == "template" && l == "initial-template" && u == XSL_NS) {
                    self.owed("XTSE0080", n, format!("xsl:{local} is named in the reserved namespace {u}"));
                }
            }
        }
        match local {
            "template" => {
                if !has(self, "match") && (has(self, "mode") || has(self, "priority")) {
                    self.owed("XTSE0500", n, "xsl:template with a mode or a priority and no match".into());
                }
                if let Some(p) = self.attr(n, "priority").filter(|p| !p.trim().trim_start_matches(['-', '+']).chars().all(|c| c.is_ascii_digit() || c == '.') || p.trim().is_empty()) {
                    self.owed("XTSE0530", n, format!("priority=\"{p}\" is no decimal"));
                }
                if let Some(m) = self.attr(n, "mode") {
                    let t: Vec<&str> = m.split_whitespace().collect();
                    if t.is_empty() || t.iter().enumerate().any(|(i, x)| t[..i].contains(x)) || t.contains(&"#all") && t.len() > 1 {
                        self.owed("XTSE0550", n, format!("mode=\"{m}\" is no list of modes"));
                    }
                }
                for ci in of("context-item") {
                    if self.attr(ci, "use").as_deref().map(str::trim) == Some("absent") && self.attr(ci, "as").is_some() {
                        self.owed("XTSE3088", ci, "xsl:context-item with use=\"absent\" and a type".into());
                    }
                    if has(self, "match") && !has(self, "name") && self.attr(ci, "use").is_some_and(|u| u.trim() != "required") {
                        self.owed("XTSE0020", ci, "a template rule's context item is always required".into());
                    }
                }
            }
            "function" => {
                for p in of("param") {
                    if self.attr(p, "select").is_some() || !self.content(p).is_empty() {
                        self.owed("XTSE0760", p, "a function's parameter with a default".into());
                    }
                    if self.yes(p, "tunnel") {
                        self.owed("XTSE0020", p, "a function's parameter that tunnels".into());
                    }
                    if self.attr(p, "required").is_some_and(|v| matches!(v.trim(), "no" | "false" | "0")) {
                        self.owed("XTSE0020", p, "a function's parameter is always required".into());
                    }
                }
                let of = |a: &str| self.attr(n, a).map(|v| matches!(v.trim(), "yes" | "true" | "1"));
                if let (Some(x), Some(y)) = (of("override"), of("override-extension-function")) {
                    if x != y {
                        self.owed("XTSE0020", n, "override and override-extension-function differ".into());
                    }
                }
            }
            "variable" | "param" => {
                let top = n.parent().is_some_and(|p| is_xsl(p, "stylesheet") || is_xsl(p, "transform") || is_xsl(p, "package"));
                if self.yes(n, "static") && !top {
                    self.owed("XTSE0020", n, "static=\"yes\" on a local declaration".into());
                }
                if self.yes(n, "static") && self.attr(n, "visibility").is_some_and(|v| v.trim() != "private") {
                    self.owed("XTSE0020", n, "a static variable that is not private".into());
                }
                if self.yes(n, "static") && !kids.is_empty() && !self.forwards(n) {
                    self.owed("XTSE0010", n, "a static declaration with content".into());
                }
                if local == "param" && top && self.yes(n, "tunnel") {
                    self.owed("XTSE0020", n, "a stylesheet parameter that tunnels".into());
                }
                if local == "param" && self.yes(n, "required") && (has(self, "select") || !kids.is_empty()) {
                    self.owed("XTSE0010", n, "a required parameter with a default".into());
                }
            }
            "number" if has(self, "value") && ["select", "level", "count", "from"].iter().any(|a| has(self, a)) => self.owed("XTSE0975", n, "xsl:number with a value and what would find one".into()),
            "for-each-group" => {
                let by: Vec<&str> = ["group-by", "group-adjacent", "group-starting-with", "group-ending-with"].into_iter().filter(|a| has(self, a)).collect();
                if by.len() != 1 {
                    self.owed("XTSE1080", n, format!("xsl:for-each-group with {} grouping attributes", by.len()));
                }
            }
            "analyze-string" if of("matching-substring").next().is_none() && of("non-matching-substring").next().is_none() => self.owed("XTSE1130", n, "xsl:analyze-string with neither branch".into()),
            "key" => {
                if has(self, "use") == !kids.is_empty() {
                    self.owed("XTSE1205", n, "xsl:key needs use, or content, and not both".into());
                }
                if let Some(c) = self.attr(n, "collation").filter(|c| !known(c.trim())) {
                    self.owed("XTSE1210", n, format!("xsl:key's collation {c} is not known here"));
                }
            }
            "perform-sort" if has(self, "select") && kids.iter().any(|k| !is_xsl(*k, "sort") && !is_xsl(*k, "fallback")) => self.owed("XTSE1040", n, "xsl:perform-sort with a select attribute and a sequence constructor".into()),
            "try" if has(self, "select") && kids.iter().any(|k| !is_xsl(*k, "catch") && !is_xsl(*k, "fallback")) => self.owed("XTSE3140", n, "xsl:try with a select attribute and a sequence constructor".into()),
            "merge-source" if has(self, "for-each-item") && (has(self, "for-each-source") || self.yes(n, "streamable")) => self.owed("XTSE3195", n, "xsl:merge-source with for-each-item and for-each-source or streamable".into()),
            "mode" if self.attr(n, "typed").is_some_and(|v| !matches!(v.trim(), "yes" | "no" | "true" | "false" | "1" | "0" | "strict" | "lax" | "unspecified")) => self.owed("XTSE0020", n, "typed is no value xsl:mode permits".into()),
            "context-item" if self.attr(n, "as").is_some_and(|v| v.trim().ends_with(['?', '*', '+']) && !v.contains('(')) => self.owed("XTSE0020", n, "a context item's type with an occurrence indicator".into()),
            "sort" if self.attr(n, "lang").is_some_and(|v| !v.contains('{') && !v.trim().is_empty() && !v.trim().chars().all(|c| c.is_ascii_alphanumeric() || c == '-')) => self.owed("XTSE0020", n, "lang is no language".into()),
            "mode" if !has(self, "name") && self.attr(n, "visibility").is_some_and(|v| v.trim() != "private") => self.owed("XTSE0020", n, "the unnamed mode is always private".into()),
            "break" | "next-iteration" => self.iterating(n, local),
            "package" => {
                if let Some(v) = self.attr(n, "package-version") {
                    let (number, name) = v.trim().split_once('-').map_or((v.trim(), None), |(a, b)| (a, Some(b)));
                    if number.is_empty() || !number.split('.').all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit())) || name.is_some_and(|s| !rt::is_ncname(s)) {
                        self.owed("XTSE0020", n, format!("package-version=\"{v}\" is no version"));
                    }
                }
            }
            _ => {}
        }
        // sibling rules
        let mut stable = false;
        for (i, s) in of("sort").enumerate() {
            stable |= i > 0 && self.attr(s, "stable").is_some();
        }
        if stable {
            self.owed("XTSE1017", n, "a stable attribute on a later xsl:sort".into());
        }
        let params: Vec<String> = of("param").filter_map(|p| self.c.name_attr(p, "name").ok().flatten()).collect();
        if params.iter().enumerate().any(|(i, p)| params[..i].contains(p)) && !matches!(local, "stylesheet" | "transform" | "package") {
            self.owed("XTSE0580", n, "two parameters of one name".into());
        }
        // an element that stands only where its parent's syntax says
        let parent = n.parent().and_then(|p| xsl_local(p));
        if matches!(local, "with-param" | "sort" | "when" | "otherwise" | "matching-substring" | "non-matching-substring" | "catch" | "on-completion" | "merge-source" | "merge-action" | "merge-key" | "output-character") && parent.is_none() {
            self.owed("XTSE0010", n, format!("xsl:{local} where its parent does not permit it"));
        }
        if matches!(local, "template" | "key" | "number" | "for-each-group" | "accumulator-rule") {
            for a in ["match", "count", "from", "group-starting-with", "group-ending-with"] {
                if let Some(p) = self.attr(n, a) {
                    self.pattern(n, &p);
                }
            }
        }
    }

    /// What may follow xsl:on-empty in a sequence constructor (XSLT 3.0
    /// §8.4.2), and an xsl:sort that use-when excludes.
    fn empties(&mut self, n: Node<'a>, kids: &[Node<'a>]) {
        if let Some(i) = kids.iter().position(|k| is_xsl(*k, "on-empty")) {
            if kids[i + 1..].iter().any(|k| !is_xsl(*k, "fallback") && !is_xsl(*k, "catch")) {
                self.owed("XTSE0010", kids[i], "xsl:on-empty with something after it".into());
            }
        }
        let left_out: Vec<Node<'a>> = n.children().filter(|k| k.kind() == NodeKind::Element && std_attr(*k, "use-when").is_some() && !self.kept(*k)).collect();
        for k in left_out {
            if is_xsl(k, "sort") {
                self.note("use-when-on-sort", "XSLT 3.0 §3.13.1", k, "use-when on xsl:sort is ignored".into());
            }
            self.static_base(k);
        }
    }

    fn static_base(&mut self, n: Node<'a>) {
        if std_attr(n, "use-when").is_some_and(|v| v.contains("static-base-uri()")) {
            self.note("use-when-base-uri", "XSLT 3.0 §3.13.1", n, "static-base-uri() in use-when is absent".into());
        }
    }

    /// xsl:break and xsl:next-iteration stand in an xsl:iterate's tail (XSLT
    /// 3.0 §7.2).
    fn iterating(&mut self, n: Node<'a>, local: &str) {
        let mut c = n;
        loop {
            let Some(p) = c.parent().filter(|p| p.kind() == NodeKind::Element) else { break };
            let last = self.content(p).into_iter().rfind(|k| !is_xsl(*k, "fallback") && !is_xsl(*k, "catch"));
            let tail = last.is_some_and(|l| l.is_same(&c)) || matches!(xsl_local(c), Some("when" | "otherwise" | "catch" | "matching-substring"));
            if is_xsl(p, "iterate") {
                if !tail {
                    self.owed("XTSE3120", n, format!("xsl:{local} is not in a tail position"));
                }
                return;
            }
            if !matches!(xsl_local(p), Some("if" | "choose" | "when" | "otherwise" | "try" | "catch")) {
                let inside = { let mut q = Some(p); let mut r = false; while let Some(x) = q { r |= is_xsl(x, "iterate"); q = x.parent(); } r };
                let code = if inside { "XTSE3120" } else { "XTSE0010" };
                return self.owed(code, n, format!("xsl:{local} is not in the tail of an xsl:iterate"));
            }
            if !tail {
                return self.owed("XTSE3120", n, format!("xsl:{local} is not in a tail position"));
            }
            c = p;
        }
        self.owed("XTSE0010", n, format!("xsl:{local} outside an xsl:iterate"));
    }

    fn pattern(&mut self, n: Node<'a>, p: &str) {
        let own = unquoted(p);
        let t = own.trim();
        if calls_own(t, "current-group") {
            self.owed("XTSE1060", n, "current-group() in a pattern".into());
        }
        if calls_own(t, "current-grouping-key") {
            self.owed("XTSE1070", n, "current-grouping-key() in a pattern".into());
        }
        if predicate_pattern_within(t) {
            self.owed("XTSE0340", n, "a predicate pattern that is not the whole pattern".into());
        }
        if t.contains("child::document-node()") {
            self.note("child-document-pattern", "XSLT 3.0 §5.5.3", n, "a document node is no element's child, and this processor matches one".into());
        }
        if t.contains("regex-group(") {
            self.note("regex-group-pattern", "XSLT 3.0 §17.2", n, "regex-group() in a pattern reads no captured group".into());
        }
    }

    /// The constructs known to be evaluated wrongly, where the tree shows one.
    fn known(&mut self, n: Node<'a>, local: &str) {
        let has = |w: &Self, a: &str| w.attr(n, a).is_some();
        let value = |w: &Self, a: &str| w.attr(n, a).unwrap_or_default();
        let inside = |l: &str| { let mut c = n.parent(); let mut r = None; while let Some(e) = c { if is_xsl(e, l) { r = Some(e); break; } c = e.parent(); } r };
        match local {
            "namespace-alias" if value(self, "stylesheet-prefix").trim() == "#default" || value(self, "result-prefix").trim() == "#default" => self.note("default-namespace-alias", "XSLT 3.0 §11.1.4", n, "an alias from or to the default namespace is not applied".into()),
            "merge-key" if calls(&value(self, "select"), &["position()", "last()"]) => self.note("merge-key-position", "XSLT 3.0 §15.5", n, "position() and last() in xsl:merge-key are 1".into()),
            "evaluate" => {
                if has(self, "base-uri") {
                    self.note("evaluate-base-uri", "XSLT 3.0 §10.4.1", n, "xsl:evaluate's base-uri does not reach the expression".into());
                }
                if collation_in_force(n).is_some_and(|c| !c.ends_with("/collation/codepoint")) {
                    self.note("evaluate-collation", "XSLT 3.0 §10.4.1", n, "the default collation does not reach xsl:evaluate's expression".into());
                }
            }
            "key" => {
                let asked = self.c.roots.iter().any(|(r, _)| r.text_mentions("key("));
                if asked && (value(self, "match").contains("namespace-node()") || value(self, "match").contains("namespace::")) {
                    self.note("key-namespace-nodes", "XSLT 3.0 §20.2.1", n, "a key that matches namespace nodes finds nothing".into());
                }
            }
            "for-each-group" if !has(self, "collation") && (has(self, "group-by") || has(self, "group-adjacent")) && collation_in_force(n).is_some_and(|c| !c.ends_with("/collation/codepoint")) => self.note("grouping-collation", "XSLT 3.0 §14.1", n, "grouping takes the codepoint collation, not the default one".into()),
            "copy" if !has(self, "select") => {
                let mut near: Vec<Node<'a>> = vec![n];
                let mut hit = false;
                while let Some(e) = near.pop() {
                    for k in e.children().filter(|k| k.kind() == NodeKind::Element) {
                        hit |= k.attributes().any(|a| calls(a.value().unwrap_or_default(), &["position()", "last()"])) && xsl_local(k) != Some("sort");
                        if !matches!(xsl_local(k), Some("for-each" | "for-each-group" | "iterate" | "analyze-string" | "copy" | "merge" | "source-document")) {
                            near.push(k);
                        }
                    }
                }
                if hit {
                    self.note("copy-focus", "XSLT 3.0 §11.9.1", n, "position() and last() inside xsl:copy are 1, not the focus's".into());
                }
            }
            "strip-space" | "preserve-space" if n.parent().is_some_and(|p| p.children().any(|o| xsl_local(o).is_some_and(|l| l != local && matches!(l, "strip-space" | "preserve-space")) && inherited(o, "xpath-default-namespace") != inherited(n, "xpath-default-namespace") && self.attr(o, "elements").unwrap_or_default().split_whitespace().any(|t| value(self, "elements").split_whitespace().any(|u| u == t)))) => self.note("strip-space-namespace", "XSLT 3.0 §4.4.2", n, "xpath-default-namespace is not applied to the names of xsl:strip-space and xsl:preserve-space".into()),
            _ => {}
        }
        for a in n.attributes() {
            let Some(q) = a.name() else { continue };
            if q.namespace.is_none() && q.local.starts_with('_') && STANDARD.contains(&&q.local[1..]) && &q.local[1..] != "use-when" && (&*q.local != "_version" || plain_attr(n, "version").is_some()) {
                self.note("shadow-standard-attribute", "XSLT 3.0 §3.13.2", n, format!("{} is not read as its attribute's value", q.local));
            }
            let v = a.value().unwrap_or_default();
            if matches!(&*q.local, "mode") && v.trim() == "#current" && local == "apply-templates" && (inside("function").is_some() || inside("template").is_none() && inside("attribute-set").is_none()) {
                self.note("current-mode", "XSLT 3.0 §6.6.2", n, "mode=\"#current\" in a function or a global variable is the caller's mode, not the unnamed one".into());
            }
        }
        self.static_base(n);
    }

    /// The rules between declarations.
    fn package(&mut self, roots: &[(Node<'a>, String)], decls: &[(Node<'a>, usize)]) {
        let _ = roots;
        let of = |l: &'static str| decls.iter().filter(move |(n, _)| is_xsl(*n, l));
        let name = |w: &Self, n: Node<'a>| w.c.name_attr(n, "name").ok().flatten();
        // two of one name at one precedence that differ, or that may not be two
        let mut pairs: Vec<(&'static str, Node<'a>, String)> = Vec::new();
        for (l, code) in [("character-map", "XTSE1580"), ("accumulator", "XTSE3350")] {
            let all: Vec<_> = of(l).map(|(n, p)| (*n, *p, name(self, *n))).collect();
            for (i, (n, p, k)) in all.iter().enumerate() {
                let higher = all.iter().any(|(_, q, j)| j == k && q > p);
                if !higher && all[..i].iter().any(|(_, q, j)| j == k && q == p) {
                    pairs.push((code, *n, format!("two xsl:{l} declarations of one name")));
                }
            }
        }
        let differ = |w: &Self, l: &'static str, attrs: &[&'static str]| -> Option<(Node<'a>, &'static str)> {
            let all: Vec<_> = of(l).map(|(n, p)| (*n, *p, name(w, *n))).collect();
            for (i, (n, p, k)) in all.iter().enumerate() {
                for (m, q, j) in &all[..i] {
                    if j != k || q != p {
                        continue;
                    }
                    for a in attrs {
                        let (x, y) = (w.attr(*n, a), w.attr(*m, a));
                        let higher = all.iter().any(|(o, r, h)| h == k && r > p && w.attr(*o, a).is_some());
                        // a list of accumulators is a set
                        let boolean = element(l).is_some_and(|e| e.attributes.iter().any(|x| x.name == *a && x.values.contains(&"yes")));
                        let same = |n: Node<'a>, v: &Option<String>| v.as_deref().map(|v| {
                            let mut t: Vec<String> = match *a {
                                "use-accumulators" if v.trim() == "#all" => vec!["#all".to_string()],
                                "use-accumulators" => w.names(n, a),
                                // a picture's characters are themselves
                                _ if l == "decimal-format" => vec![v.to_string()],
                                // a method's prefix is its namespace's
                                "method" | "json-node-output-method" if v.contains(':') => w.names(n, a),
                                _ if boolean => vec![match v.trim() { "true" | "1" => "yes", "false" | "0" => "no", v => v }.to_string()],
                                _ => v.split_whitespace().map(str::to_string).collect(),
                            };
                            if *a == "use-accumulators" {
                                t.sort();
                            }
                            t
                        });
                        if x.is_some() && y.is_some() && !higher && same(*n, &x) != same(*m, &y) {
                            return Some((*n, a));
                        }
                    }
                }
            }
            None
        };
        let output: Vec<&'static str> = element("output").map(|e| e.attributes.iter().map(|a| a.name).filter(|a| !matches!(*a, "name" | "cdata-section-elements" | "suppress-indentation" | "use-character-maps")).collect()).unwrap_or_default();
        let format: Vec<&'static str> = element("decimal-format").map(|e| e.attributes.iter().map(|a| a.name).filter(|a| *a != "name").collect()).unwrap_or_default();
        if let Some((n, a)) = differ(self, "output", &output) {
            pairs.push(("XTSE1560", n, format!("two xsl:output declarations give {a} two values")));
        }
        if let Some((n, a)) = differ(self, "decimal-format", &format) {
            pairs.push(("XTSE1290", n, format!("two xsl:decimal-format declarations give {a} two values")));
        }
        // their effective values, whatever their precedence
        let keys: Vec<(Node<'a>, Option<String>, String, bool)> = of("key").map(|(n, _)| (*n, name(self, *n), self.attr(*n, "collation").map(|c| c.trim().to_string()).or_else(|| collation_in_force(*n)).unwrap_or_else(|| CODEPOINT.to_string()), self.yes(*n, "composite"))).collect();
        for (i, (n, k, collation, composite)) in keys.iter().enumerate() {
            let Some((_, _, c, p)) = keys[..i].iter().find(|(_, j, ..)| j == k) else { continue };
            if c != collation {
                pairs.push(("XTSE1220", *n, "two xsl:key declarations of one name with two collations".into()));
            }
            if p != composite {
                pairs.push(("XTSE1222", *n, "two xsl:key declarations of one name that differ in composite".into()));
            }
        }
        // a decimal format is all the declarations of its name together, an
        // attribute's value that of the highest precedence (XSLT 3.0 §5.4)
        let formats: Vec<(Node<'a>, usize, Option<String>)> = of("decimal-format").map(|(n, p)| (*n, *p, name(self, *n))).collect();
        for (i, (n, _, k)) in formats.iter().enumerate() {
            if formats[i + 1..].iter().any(|(_, _, j)| j == k) {
                continue;
            }
            let ch = |a: &str, d: char| formats.iter().filter(|(_, _, j)| j == k).filter_map(|(m, p, _)| Some((p, self.attr(*m, a)?.chars().next()?))).max_by_key(|(p, _)| **p).map_or(d, |(_, c)| c);
            let z = ch("zero-digit", '0');
            if !z.is_numeric() || z.is_ascii() && z != '0' {
                pairs.push(("XTSE1295", *n, format!("zero-digit=\"{z}\" is no digit of value zero")));
                continue;
            }
            let roles = [ch("decimal-separator", '.'), ch("grouping-separator", ','), ch("percent", '%'), ch("per-mille", '\u{2030}'), z, ch("digit", '#'), ch("pattern-separator", ';')];
            if let Some((_, c)) = roles.iter().enumerate().find(|(i, c)| roles[..*i].contains(c)) {
                pairs.push(("XTSE1300", *n, format!("the character {c} in two roles of one decimal format")));
            }
        }
        // one name stripped and preserved at one precedence
        let test = |n: Node<'a>, t: &str| match t.split_once(':') {
            Some((p, l)) if p != "*" && !t.starts_with("Q{") => format!("Q{{{}}}{l}", namespaces(n).iter().find(|(q, _)| q == p).map(|(_, u)| u.clone()).unwrap_or_default()),
            None if t != "*" && !t.starts_with("Q{") => format!("Q{{{}}}{t}", inherited(n, "xpath-default-namespace").unwrap_or_default().trim()),
            _ => t.to_string(),
        };
        let space: Vec<(Node<'a>, usize, Vec<String>)> = decls.iter().filter(|(n, _)| is_xsl(*n, "strip-space") || is_xsl(*n, "preserve-space")).map(|(n, p)| (*n, *p, self.attr(*n, "elements").unwrap_or_default().split_whitespace().map(|t| test(*n, t)).collect())).collect();
        for (i, (n, p, names)) in space.iter().enumerate() {
            if let Some(t) = names.iter().find(|t| space[..i].iter().any(|(m, q, others)| q == p && xsl_local(*m) != xsl_local(*n) && others.contains(t))) {
                pairs.push(("XTSE0270", *n, format!("{} both stripped and preserved", t.trim())));
            }
        }
        let aliases: Vec<(Node<'a>, usize, Option<String>, Option<String>)> = of("namespace-alias").map(|(n, p)| { let uri = |a: &str| { let ns = namespaces(*n); let v = self.attr(*n, a)?; let k = if v.trim() == "#default" { String::new() } else { v.trim().to_string() }; ns.iter().find(|(q, _)| *q == k).map(|(_, u)| u.clone()) }; (*n, *p, uri("stylesheet-prefix"), uri("result-prefix")) }).collect();
        for (i, (n, p, from, to)) in aliases.iter().enumerate() {
            if !aliases.iter().any(|(_, q, f, _)| f == from && q > p) && aliases[..i].iter().any(|(_, q, f, t)| q == p && f == from && t != to) {
                pairs.push(("XTSE0810", *n, "one namespace aliased to two".into()));
            }
        }
        let mode: Vec<&'static str> = element("mode").map(|e| e.attributes.iter().map(|a| a.name).filter(|a| !matches!(*a, "name")).collect()).unwrap_or_default();
        if let Some((n, a)) = differ(self, "mode", &mode) {
            pairs.push(("XTSE0545", n, format!("two xsl:mode declarations give {a} two values")));
        }
        // what is named and is not there
        let sets: Vec<String> = of("attribute-set").filter_map(|(n, _)| name(self, *n)).collect();
        for (n, _) in of("attribute-set") {
            if let Some(s) = self.names(*n, "use-attribute-sets").into_iter().find(|s| !sets.contains(s)) {
                pairs.push(("XTSE0710", *n, format!("there is no xsl:attribute-set named {s}")));
            }
        }
        // xsl:with-param names a parameter of the template called (2.0 and later)
        let named: Vec<(Option<String>, Node<'a>)> = of("template").map(|(n, _)| (name(self, *n), *n)).collect();
        let mut todo: Vec<Node<'a>> = decls.iter().map(|(n, _)| *n).collect();
        let modes: Vec<Option<String>> = of("mode").map(|(n, _)| name(self, *n)).collect();
        let strict_modes = self.c.root.is_some_and(|r| is_xsl(r, "package") && self.attr(r, "declared-modes").is_none_or(|v| !matches!(v.trim(), "no" | "false" | "0")));
        let mut undeclared: Option<(Node<'a>, String)> = None;
        while let Some(n) = todo.pop() {
            if std_attr(n, "use-when").is_some() && !self.kept(n) {
                continue;
            }
            todo.extend(n.children().filter(|k| k.kind() == NodeKind::Element));
            if is_xsl(n, "call-template") && self.version(n) >= 2.0 {
                if let Some((_, t)) = name(self, n).and_then(|k| { let m: Vec<_> = named.iter().filter(|(j, _)| j.as_ref() == Some(&k)).collect(); (m.len() == 1).then(|| m[0].clone()) }) {
                    let has: Vec<String> = self.content(t).into_iter().filter(|p| is_xsl(*p, "param") && !self.yes(*p, "tunnel")).filter_map(|p| name(self, p)).collect();
                    for w in self.content(n).into_iter().filter(|w| is_xsl(*w, "with-param") && !self.yes(*w, "tunnel")) {
                        if let Some(k) = name(self, w).filter(|k| !has.contains(k)) {
                            pairs.push(("XTSE0680", n, format!("the template called has no parameter {k}")));
                        }
                    }
                }
            }
            if strict_modes && (is_xsl(n, "template") && self.attr(n, "match").is_some() || is_xsl(n, "apply-templates")) {
                let given = self.attr(n, "mode").or_else(|| inherited(n, "default-mode").map(str::to_string)).unwrap_or_else(|| "#unnamed".into());
                for m in given.split_whitespace() {
                    let k = match m {
                        "#all" | "#current" => continue,
                        "#default" | "#unnamed" => None,
                        q => resolve_qname(n, q, false).ok().map(|(u, l)| wire(&u, &l)),
                    };
                    if !modes.contains(&k) {
                        undeclared.get_or_insert((n, m.to_string()));
                    }
                }
            }
        }
        if let Some((n, m)) = undeclared {
            pairs.push(("XTSE3085", n, format!("the mode {m} is used and not declared, in a package that declares its modes")));
        }
        for (code, n, what) in pairs {
            self.owed(code, n, what);
        }
    }

    fn names(&self, n: Node<'a>, a: &str) -> Vec<String> {
        self.attr(n, a).unwrap_or_default().split_whitespace().filter_map(|q| resolve_qname(n, q, false).ok()).map(|(u, l)| wire(&u, &l)).collect()
    }
}

/// The expression TEXT less its comments, its string literals empty.
fn unquoted(text: &str) -> String {
    let (mut out, mut rest) = (String::new(), text);
    while let Some(c) = rest.chars().next() {
        if c == '"' || c == '\'' {
            rest = rest[1..].find(c).map_or("", |i| &rest[i + 2..]);
            out.push_str("''");
        } else if rest.starts_with("(:") {
            let (mut depth, mut i) = (1, 2);
            while depth > 0 && i < rest.len() {
                match &rest.as_bytes()[i..] {
                    [b'(', b':', ..] => (depth, i) = (depth + 1, i + 2),
                    [b':', b')', ..] => (depth, i) = (depth - 1, i + 2),
                    _ => i += 1,
                }
            }
            rest = rest.get(i..).unwrap_or("");
            out.push(' ');
        } else {
            out.push(c);
            rest = &rest[c.len_utf8()..];
        }
    }
    out
}

/// Does TEXT call the standard function LOCAL with no argument, unprefixed or
/// as fn:LOCAL?
fn calls_own(text: &str, local: &str) -> bool {
    text.match_indices(local).any(|(i, _)| {
        let before = text[..i].strip_suffix("fn:").unwrap_or(&text[..i]);
        !before.ends_with(|c: char| c.is_alphanumeric() || matches!(c, '-' | '_' | '.' | ':' | '}' | '$')) && text[i + local.len()..].trim_start().strip_prefix('(').is_some_and(|r| r.trim_start().starts_with(')'))
    })
}

/// Is the PredicatePattern `.[…]' an operand in the pattern T, which is to be
/// the whole of one (XSLT 3.0 §5.5.2's Pattern30)? T has no comment or quoted
/// text; what stands within a predicate or an argument is no pattern.
fn predicate_pattern_within(t: &str) -> bool {
    // the text outside brackets, a predicate written `[]'; a parenthesis is
    // an argument list's where a name or a kind test is before it
    let (mut flat, mut square, mut args) = (String::new(), 0usize, Vec::new());
    for c in t.chars() {
        match c {
            '[' => {
                if square == 0 && !args.contains(&true) {
                    flat.push('[');
                }
                square += 1;
            }
            ']' => {
                square = square.saturating_sub(1);
                if square == 0 && !args.contains(&true) {
                    flat.push(']');
                }
            }
            _ if square > 0 => {}
            '(' => {
                let call = flat.trim_end().ends_with(|c: char| c.is_alphanumeric() || matches!(c, '-' | '_')) && !["union", "intersect", "except"].iter().any(|o| flat.trim_end().ends_with(o));
                if !call && !args.contains(&true) {
                    flat.push('(');
                }
                args.push(call);
            }
            ')' => {
                let call = args.pop().unwrap_or(false);
                if !call && !args.contains(&true) {
                    flat.push(')');
                }
            }
            c if !args.contains(&true) => flat.push(c),
            _ => {}
        }
    }
    let flat: String = flat.split_whitespace().collect::<Vec<_>>().join(" ");
    let dot = |s: &str| { let s = s.trim().trim_start_matches(['(', ' ']); s.starts_with('.') && !s.starts_with("..") };
    let operands: Vec<&str> = flat.split('|').flat_map(|s| s.split(" union ")).flat_map(|s| s.split(" intersect ")).flat_map(|s| s.split(" except ")).collect();
    let whole = flat.trim_start_matches('.').trim_start().chars().all(|c| matches!(c, '[' | ']' | ' '));
    operands.iter().any(|o| dot(o)) && !whole
}

/// Does the expression TEXT call one of NAMES outside a predicate?
fn calls(text: &str, names: &[&str]) -> bool {
    let (mut depth, mut flat) = (0i32, String::new());
    for c in text.chars() {
        match c {
            '[' => depth += 1,
            ']' => depth -= 1,
            _ if depth == 0 => flat.push(c),
            _ => {}
        }
    }
    names.iter().any(|n| flat.contains(n))
}

trait Mentions {
    fn text_mentions(&self, s: &str) -> bool;
}

impl Mentions for NodeRef<'_> {
    /// Does an attribute in this subtree hold S?
    fn text_mentions(&self, s: &str) -> bool {
        self.attributes().any(|a| a.value().unwrap_or_default().contains(s)) || self.children().any(|k| k.kind() == NodeKind::Element && k.text_mentions(s))
    }
}
