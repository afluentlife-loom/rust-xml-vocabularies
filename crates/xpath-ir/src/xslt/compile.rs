//! The stylesheet read and compiled (XSLT 3.0 §3-§10): its modules, their
//! import precedence, use-when and shadow attributes, the declarations,
//! and every sequence constructor as an instruction tree.

mod notices;
mod streamable;

pub use streamable::Verdicts;

use super::exec::{Coerced, Required, SeqCtorExpr};
use super::ir::*;
use super::pattern::Pattern;
use super::XSL_NS;
use crate::ctx::{Cx, Dyn, Frame};
use crate::ir::Ir;
use crate::parse::peg::Mode as PegMode;
use crate::parse::write::Statics;
use crate::parse::ReadOptions;
use crate::plan::{CompileError, Compiler, Expr, Scope, StaticContext};
use crate::types::SeqType;
use crate::xqeval::UserFn;
use std::collections::HashMap;
use std::sync::Arc;
use xdm::arena::TreeArena;
use xdm::rt::{self, Focus, Item, OnNoMatch};
use xdm::tree::QName;
use xdm::{AtomicValue, Document, NodeKind, NodeRef, XdmError, XdmResult};

/// Where a stylesheet's other modules and documents come from: the bytes
/// at an absolute URI.
pub trait Resources: Sync {
    fn read(&self, uri: &str) -> Option<Vec<u8>>;
    /// The external entity or DTD subset at URI that a module names (cl
    /// plan-0699): none, the default, leaves them to xdm::dtd's rules, which
    /// refuse what no host supplied (cl plan-0442).
    fn entity(&self, uri: &str) -> Option<Vec<u8>> {
        let _ = uri;
        None
    }
    /// The limits on the stylesheet's static expressions, which are evaluated
    /// while it is compiled (cl plan-0725): one quota for them all, from the
    /// compilation's start; none, the default.
    fn quota(&self) -> crate::ctx::Quota {
        crate::ctx::Quota::default()
    }
}

/// TEXT parsed as the module at URI, its external entities RES's.
fn parse_module(text: &str, uri: &str, res: &dyn Resources) -> XdmResult<std::rc::Rc<Document>> {
    xdm::dtd::with_loader(&|u| res.entity(u), || Document::parse_at(text, uri))
}

type CResult<T> = Result<T, XdmError>;

fn static_err(code: &str, msg: impl Into<String>) -> XdmError {
    XdmError::new(code, msg.into())
}

fn not_yet(what: impl std::fmt::Display) -> XdmError {
    crate::plan::not_yet_error("xslt", what)
}

fn compile_error(e: CompileError) -> XdmError {
    match e {
        CompileError::Static(e) => e,
        CompileError::NotYet { bucket, key } => crate::plan::not_yet_error(bucket, key),
    }
}

/// A document's text: UTF-8 or UTF-16 by its byte order mark, ISO-8859-1
/// when its XML declaration says so (as xslt-runner's decode reads a
/// source).
pub fn decode(bytes: &[u8]) -> Option<String> {
    let head = String::from_utf8_lossy(&bytes[..bytes.len().min(200)]).to_ascii_lowercase();
    if head.contains("encoding=\"iso-8859-1\"") || head.contains("encoding='iso-8859-1'") || head.contains("encoding=\"latin1\"") {
        return Some(bytes.iter().map(|b| *b as char).collect());
    }
    crate::ctx::decode_text(bytes)
}

/// TEXT compiled as a stylesheet whose base URI is BASE, on a thread with
/// the parser's stack (every expression and pattern is read by it).
pub fn compile_text(text: &str, base: &str, res: &dyn Resources) -> XdmResult<Arc<Stylesheet>> {
    compile_text_with(text, base, res, &[])
}

/// [`compile_text`] with values for its static parameters (§9.6:
/// fn:transform's static-params), by the plan's names.
pub fn compile_text_with(text: &str, base: &str, res: &dyn Resources, statics: &[(String, Vec<AtomicValue>)]) -> XdmResult<Arc<Stylesheet>> {
    // each value crosses to the compiler's stack as its type and lexical
    // form, and is cast back there: a value is not Send, and until cl
    // plan-0601 it crossed as its string alone, so a static `false()'
    // arrived as "false", whose effective boolean value is true (XSLT30TS
    // xml-to-json-A/B's use-when="$use-xslt-implementation")
    let statics: Vec<(String, Vec<(&'static str, String)>)> = statics.iter().map(|(n, v)| (n.clone(), v.iter().map(|a| (a.type_name(), a.string_value())).collect())).collect();
    crate::parse::on_stack(crate::parse::STACK, || {
                let doc = parse_module(text, base, res).map_err(|e| (if e.code == "XDMK0001" { "XTSE0010".to_string() } else { e.code.clone() }, format!("the stylesheet is not well-formed: {e}")))?;
                let typed = |t: &str, x: &str| match t.strip_prefix("xs:") {
                    Some(local) if local != "string" => xdm::rt::coerce::cast_atomic(AtomicValue::string(x), local).unwrap_or_else(|_| AtomicValue::string(x)),
                    _ => AtomicValue::string(x),
                };
                let statics: Vec<(String, Vec<AtomicValue>)> = statics.iter().map(|(n, v)| (n.clone(), v.iter().map(|(t, x)| typed(t, x)).collect())).collect();
                compile_parsed(doc, base, res, statics).map_err(|e| (e.code, e.message))
            })
            .unwrap_or_else(|_| Err(("XDMK0001".to_string(), "the compiler panicked".to_string())))
    .map_err(|(code, message)| XdmError::new(&code, message))
}

/// The stylesheet tree NODE (a document node or its element) compiled: its
/// text, as the kernel serializes it, compiled.
pub fn compile_document(node: NodeRef<'_>, base: &str, res: &dyn Resources) -> XdmResult<Arc<Stylesheet>> {
    let mut b = xdm::builder::Builder::new();
    rt::copy_of(&mut b, &[Item::Node(node)]);
    let doc = b.finish();
    let p = xdm::serialize::SerializationParams { omit_xml_declaration: true, ..xdm::serialize::SerializationParams::default() };
    let text = xdm::serialize::serialize_xml(&doc.root(), &p);
    compile_text(&text, base, res)
}

fn compile_parsed(doc: std::rc::Rc<Document>, base: &str, res: &dyn Resources, supplied: Vec<(String, Vec<AtomicValue>)>) -> XdmResult<Arc<Stylesheet>> {
    let arena = TreeArena::new();
    let doc: &Document = arena.alloc(doc);
    let root = doc.root_ref().children().find(|c| c.kind() == NodeKind::Element).ok_or_else(|| static_err("XTSE0010", "the stylesheet has no element"))?;
    let mut c = C::new(res, &arena);
    c.meter.arm(res.quota()).map_err(|m| static_err(crate::ctx::QUOTA_CODE, m))?;
    c.supplied = supplied;
    c.root = Some(root);
    c.load(root, base.to_string(), &mut vec![base.to_string()])?;
    c.finish()
}

/// Every streamability verdict of the stylesheet TEXT at BASE (cl
/// plan-0699): what it declares streamable, each construct alone, then each
/// template rule as if every mode were — would it stream as written? The
/// stylesheet's own static errors are its errors; XTSE3430 is a row.
pub fn streamability_report(text: &str, base: &str, res: &dyn Resources) -> XdmResult<Vec<Verdicts>> {
    crate::parse::on_stack(crate::parse::STACK, || {
        let run = || -> XdmResult<Vec<Verdicts>> {
            let arena = TreeArena::new();
            let doc: &Document = arena.alloc(parse_module(text, base, res)?);
            let root = doc.root_ref().children().find(|c| c.kind() == NodeKind::Element).ok_or_else(|| static_err("XTSE0010", "the stylesheet has no element"))?;
            let mut c = C::new(res, &arena);
            c.root = Some(root);
            c.report = Some(Vec::new());
            c.load(root, base.to_string(), &mut vec![base.to_string()])?;
            c.finish_reporting().map(|(_, rows)| rows)
        };
        run().map_err(|e| (e.code, e.message))
    })
    .unwrap_or_else(|_| Err(("XDMK0001".to_string(), "the compiler panicked".to_string())))
    .map_err(|(code, message)| XdmError::new(&code, message))
}

fn is_xsl(n: NodeRef<'_>, local: &str) -> bool {
    n.kind() == NodeKind::Element && n.name().is_some_and(|q| q.namespace.as_deref() == Some(XSL_NS) && &*q.local == local)
}

fn xsl_local<'a>(n: NodeRef<'a>) -> Option<&'a str> {
    let q = n.name()?;
    (n.kind() == NodeKind::Element && q.namespace.as_deref() == Some(XSL_NS)).then(|| &*q.local)
}

/// An attribute in no namespace.
fn plain_attr<'a>(n: NodeRef<'a>, local: &str) -> Option<&'a str> {
    n.attributes().find(|a| a.name().is_some_and(|q| q.namespace.is_none() && &*q.local == local)).and_then(|a| a.value())
}

/// An attribute in the XSLT namespace (a literal result element's xsl:*).
fn xsl_attr<'a>(n: NodeRef<'a>, local: &str) -> Option<&'a str> {
    n.attributes().find(|a| a.name().is_some_and(|q| q.namespace.as_deref() == Some(XSL_NS) && &*q.local == local)).and_then(|a| a.value())
}

/// A standard attribute (§3.4): unprefixed on an XSLT element, xsl:-
/// prefixed on any other.
fn std_attr<'a>(n: NodeRef<'a>, local: &str) -> Option<&'a str> {
    if xsl_local(n).is_some() {
        plain_attr(n, local)
    } else {
        xsl_attr(n, local)
    }
}

/// The value of a standard attribute on N or its nearest ancestor that
/// has it.
fn inherited<'a>(n: NodeRef<'a>, local: &str) -> Option<&'a str> {
    let mut c = Some(n);
    while let Some(e) = c {
        if e.kind() == NodeKind::Element {
            if let Some(v) = std_attr(e, local) {
                return Some(v);
            }
        }
        c = e.parent();
    }
    None
}

fn yes_no(v: &str, what: &str) -> CResult<bool> {
    match v.trim() {
        "yes" | "true" | "1" => Ok(true),
        "no" | "false" | "0" => Ok(false),
        o => Err(static_err("XTSE0020", format!("{what}=\"{o}\" is not yes or no"))),
    }
}

/// An expanded name as the plan writes a variable's (`local', `Q{uri}l').
pub fn wire(uri: &str, local: &str) -> String {
    if uri.is_empty() {
        local.to_string()
    } else {
        format!("Q{{{uri}}}{local}")
    }
}

/// N's in-scope namespaces: prefix → URI, "" the default (absent when
/// undeclared), the nearest declaration of each prefix.
fn namespaces(n: NodeRef<'_>) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = n.in_scope_namespaces().into_iter().filter(|(p, u)| !u.is_empty() || p.is_empty()).map(|(p, u)| (p.to_string(), u.to_string())).filter(|(p, u)| !(p.is_empty() && u.is_empty())).collect();
    if !out.iter().any(|(p, _)| p == "xml") {
        out.push(("xml".into(), crate::plan::XML_NS.into()));
    }
    out
}

/// A lexical QName attribute value read in N's namespaces; the default
/// namespace when DEFAULT. (uri, local).
fn resolve_qname(n: NodeRef<'_>, v: &str, default: bool) -> CResult<(String, String)> {
    let v = v.trim();
    if let Some(rest) = v.strip_prefix("Q{") {
        if let Some((u, l)) = rest.split_once('}') {
            return Ok((u.split_whitespace().collect::<Vec<_>>().join(" "), l.to_string()));
        }
    }
    let ns = namespaces(n);
    match v.split_once(':') {
        Some((p, l)) => {
            if !rt::is_ncname(p) || !rt::is_ncname(l) {
                return Err(static_err("XTSE0020", format!("{v} is not a QName")));
            }
            let u = ns.iter().find(|(q, _)| q == p).map(|(_, u)| u.clone()).ok_or_else(|| static_err("XTSE0280", format!("the prefix {p} of {v} is not bound")))?;
            Ok((u, l.to_string()))
        }
        None => {
            if !rt::is_ncname(v) {
                return Err(static_err("XTSE0020", format!("{v} is not a QName")));
            }
            let u = if default { ns.iter().find(|(q, _)| q.is_empty()).map(|(_, u)| u.clone()).unwrap_or_default() } else { String::new() };
            Ok((u, v.to_string()))
        }
    }
}

/// One declaration: its element, its module's import precedence and base.
struct Decl<'a> {
    el: NodeRef<'a>,
    prec: usize,
    /// The module's base URI (the static base of its expressions is the
    /// stylesheet's root module's here: plan-0039 F-list).
    _base: String,
}

struct C<'a> {
    res: &'a dyn Resources,
    arena: &'a TreeArena,
    decls: Vec<Decl<'a>>,
    simplified: Option<(NodeRef<'a>, String)>,
    prec: usize,
    /// Static variables and parameters (§9.6), for use-when and shadow
    /// attributes: name → value.
    statics: Vec<(String, Vec<AtomicValue>)>,
    /// The static declarations read, in stylesheet tree order.
    static_decls: Vec<(String, NodeRef<'a>, Vec<AtomicValue>)>,
    globals: Vec<String>,
    functions: Vec<(String, String, usize)>,
    named: HashMap<String, usize>,
    modes: Vec<String>,
    aliases: Vec<(String, String, String)>,
    base_of_root: String,
    /// The static parameters' supplied values.
    supplied: Vec<(String, Vec<AtomicValue>)>,
    /// The principal module's root element.
    root: Option<NodeRef<'a>>,
    modules_loaded: Vec<String>,
    /// Where [`streamability_report`] asks for every construct's verdict in
    /// place of XTSE3430 (cl plan-0699).
    report: Option<Vec<Verdicts>>,
    /// [`Resources::quota`], which every static expression spends from.
    meter: crate::ctx::Meter,
    /// Each module's root and URI, for the notices' walk (cl plan-0727).
    roots: Vec<(NodeRef<'a>, String)>,
}

impl<'a> C<'a> {
    fn new(res: &'a dyn Resources, arena: &'a TreeArena) -> C<'a> {
        C { res, arena, decls: Vec::new(), simplified: None, prec: 0, statics: Vec::new(), static_decls: Vec::new(), globals: Vec::new(), functions: Vec::new(), named: HashMap::new(), modes: vec!["#unnamed".to_string()], aliases: Vec::new(), base_of_root: String::new(), supplied: Vec::new(), root: None, modules_loaded: Vec::new(), report: None, roots: Vec::new(), meter: crate::ctx::Meter::default() }
    }

    // -----------------------------------------------------------------
    // modules

    fn load_doc(&self, href: &str, base: &str) -> CResult<(NodeRef<'a>, String)> {
        let uri = rt::resolve_reference(href, base);
        let uri = uri.split('#').next().unwrap_or("").to_string();
        let bytes = self.res.read(&uri).ok_or_else(|| static_err("XTSE0165", format!("no stylesheet module at {uri}")))?;
        let text = decode(&bytes).ok_or_else(|| static_err("XTSE0165", format!("{uri} is not text")))?;
        let doc = parse_module(&text, &uri, self.res).map_err(|e| static_err("XTSE0165", format!("{uri}: {e}")))?;
        let doc: &'a Document = self.arena.alloc(doc);
        let root = doc.root_ref().children().find(|c| c.kind() == NodeKind::Element).ok_or_else(|| static_err("XTSE0165", format!("{uri} has no element")))?;
        Ok((root, uri))
    }

    /// A module: what it imports first (a lower precedence), then its own
    /// declarations, its includes' in place, at the next precedence.
    fn load(&mut self, root: NodeRef<'a>, base: String, chain: &mut Vec<String>) -> CResult<()> {
        if self.base_of_root.is_empty() {
            self.base_of_root = base.clone();
        }
        self.modules_loaded.push(base.clone());
        self.roots.push((root, base.clone()));
        if !(is_xsl(root, "stylesheet") || is_xsl(root, "transform") || is_xsl(root, "package")) {
            // a simplified stylesheet module (§3.8): the element is a
            // template rule for /
            if xsl_attr(root, "version").is_none() {
                return Err(static_err("XTSE0150", "a simplified stylesheet without xsl:version"));
            }
            self.prec += 1;
            self.simplified = Some((root, base));
            return Ok(());
        }
        if is_xsl(root, "package") && root.children().any(|c| is_xsl(c, "use-package")) {
            return Err(not_yet("xsl:use-package"));
        }
        let mut own = Vec::new();
        self.flatten(root, base, &mut own, chain)?;
        self.prec += 1;
        let p = self.prec;
        for (el, b) in own {
            self.decls.push(Decl { el, prec: p, _base: b });
        }
        Ok(())
    }

    fn flatten(&mut self, root: NodeRef<'a>, base: String, own: &mut Vec<(NodeRef<'a>, String)>, chain: &mut Vec<String>) -> CResult<()> {
        self.refuse_typed_on(root)?;
        let kids: Vec<NodeRef<'a>> = root.children().filter(|c| c.kind() == NodeKind::Element).collect();
        for k in kids {
            // forwards compatible behaviour (XSLT 3.0 §3.10): an element that
            // is no declaration is ignored, its use-when with it
            let version = || inherited(k, "version").and_then(|v| v.trim().parse::<f64>().ok());
            if xsl_local(k).is_some_and(|l| l != "expose" && !notices::element(l).is_some_and(|e| e.declaration)) && version().is_some_and(|v| v > 3.0) {
                continue;
            }
            if !self.use_when(k)? {
                continue;
            }
            match xsl_local(k) {
                Some(l @ ("import" | "include")) => {
                    let href = self.attr(k, "href")?.ok_or_else(|| static_err("XTSE0010", format!("xsl:{l} without href")))?;
                    let (r, uri) = self.load_doc(&href, &base)?;
                    if chain.contains(&uri) {
                        return Err(static_err(if l == "import" { "XTSE0210" } else { "XTSE0180" }, format!("{uri} {l}s itself")));
                    }
                    chain.push(uri.clone());
                    self.modules_loaded.push(uri.clone());
                    if l == "import" {
                        self.load(r, uri, chain)?;
                    } else if is_xsl(r, "stylesheet") || is_xsl(r, "transform") || is_xsl(r, "package") {
                        self.roots.push((r, uri.clone()));
                        self.flatten(r, uri, own, chain)?;
                    } else {
                        // an included simplified module: its template rule
                        self.simplified = Some((r, uri));
                    }
                    chain.pop();
                }
                // a package this processor cannot locate: it locates none
                // (XSLT 3.0's XTSE3000: `It is a static error if no package
                // matching the package name and version specified in an
                // xsl:use-package declaration can be located', XTSE3000; cl
                // plan-0666) — until then passed over in a stylesheet, its
                // components then missing (XPST0017, XTSE0650); a package
                // module's own use is still not yet (`load')
                Some("use-package") => {
                    let name = plain_attr(k, "name").unwrap_or_default();
                    return Err(static_err("XTSE3000", format!("no package named \"{}\"{} can be located: this processor locates none", name.trim(), plain_attr(k, "package-version").map(|v| format!(" at version \"{}\"", v.trim())).unwrap_or_default())));
                }
                // this processor is not schema-aware (XSLT 3.0 §27.2: `A
                // non-schema-aware processor must signal a static error if a
                // package includes an xsl:import-schema declaration'; cl
                // plan-0715 — until then passed over)
                Some("import-schema") => return Err(static_err("XTSE1650", "xsl:import-schema needs a schema-aware processor, which this is not (use-when=\"system-property('xsl:is-schema-aware')='yes'\" leaves a declaration out)")),
                Some(l @ ("variable" | "param")) if plain_attr(k, "static").is_some_and(|v| yes_no(v, "static").unwrap_or(false)) => {
                    let _ = l;
                    self.static_variable(k)?;
                    own.push((k, base.clone()));
                }
                _ => own.push((k, base.clone())),
            }
        }
        Ok(())
    }

    /// What asks this processor for validation or for a typed node, on N's
    /// own attributes, refused (XSLT 3.0 §27.2, XTSE1660: `A
    /// non-schema-aware processor must signal a static error if a package
    /// includes an [xsl:]type attribute; or an [xsl:]validation or
    /// [xsl:]default-validation attribute with a value other than strip,
    /// preserve, or lax; or an xsl:mode element whose typed attribute is
    /// equal to yes or strict; or an as attribute whose value is a
    /// SequenceType that can only match nodes with a type annotation other
    /// than xs:untyped or xs:untypedAtomic'). `strip', `preserve' and `lax'
    /// ask nothing: each is treated `as if the value were strip' (cl
    /// plan-0715).
    fn refuse_typed_on(&self, n: NodeRef<'a>) -> CResult<()> {
        let refuse = |what: String| Err(static_err("XTSE1660", format!("{what} needs a schema-aware processor, which this is not")));
        let local = xsl_local(n);
        let of = |a: &str| if local.is_some() { self.attr(n, a) } else { Ok(xsl_attr(n, a).map(str::to_string)) };
        let name = || n.name().map(|q| q.local.to_string()).unwrap_or_default();
        if matches!(local, None | Some("element" | "attribute" | "copy" | "copy-of" | "document" | "result-document" | "source-document" | "merge-source")) {
            if let Some(t) = of("type")? {
                return refuse(format!("type=\"{t}\" on {}", name()));
            }
            if let Some(v) = of("validation")?.filter(|v| !matches!(v.trim(), "strip" | "preserve" | "lax")) {
                return refuse(format!("validation=\"{v}\" on {}", name()));
            }
        }
        if let Some(v) = of("default-validation")?.filter(|v| !matches!(v.trim(), "strip" | "preserve" | "lax")) {
            return refuse(format!("default-validation=\"{v}\" on {}", name()));
        }
        if local == Some("mode") {
            if let Some(v) = self.attr(n, "typed")?.filter(|v| matches!(v.trim(), "yes" | "true" | "1" | "strict")) {
                return refuse(format!("typed=\"{v}\" on mode"));
            }
        }
        // only element(N, T) and attribute(N, T) name a type: the text is
        // read here when it can hold one, its own errors left to its reader
        if local.is_some() {
            if let Some(t) = self.attr(n, "as")?.filter(|t| t.contains(',') && (t.contains("element") || t.contains("attribute"))) {
                if self.seq_type(n, "as").ok().flatten().is_some_and(|t| t.typed_nodes_only()) {
                    return refuse(format!("as=\"{t}\" on {}", name()));
                }
            }
        }
        Ok(())
    }

    /// [`Self::refuse_typed_on`] N and every element in it that use-when
    /// keeps.
    fn refuse_typed(&self, n: NodeRef<'a>) -> CResult<()> {
        self.refuse_typed_on(n)?;
        for k in n.children().filter(|k| k.kind() == NodeKind::Element) {
            if self.use_when(k)? {
                self.refuse_typed(k)?;
            }
        }
        Ok(())
    }

    // -----------------------------------------------------------------
    // static expressions (§9.7): use-when, shadow attributes, static
    // variables

    fn static_context(&self, n: NodeRef<'_>) -> (Statics, StaticContext) {
        let ns = namespaces(n);
        let default_element = inherited(n, "xpath-default-namespace").map(|s| s.trim().to_string()).unwrap_or_default();
        let st = Statics { namespaces: ns.iter().filter(|(p, _)| !p.is_empty()).cloned().collect(), default_element_namespace: default_element };
        let mut sc = StaticContext { xslt: true, ..StaticContext::default() };
        sc.namespaces.extend(ns.into_iter().filter(|(p, _)| !p.is_empty()));
        let version = inherited(n, "version").and_then(|v| v.trim().parse::<f64>().ok()).unwrap_or(3.0);
        sc.xpath10 = version < 2.0;
        sc.xslt40 = version > 3.0;
        sc.default_collation = collation_in_force(n);
        (st, sc)
    }

    /// TEXT, an XPath expression on element N, compiled with LOCALS in
    /// scope (the slots of the body it is in) and GLOBALS.
    fn xpath_in(&self, text: &str, n: NodeRef<'_>, locals: &[String], globals: &[String], functions: &[(String, String, usize)]) -> CResult<Expr> {
        self.xpath_based(text, n, locals, globals, functions, true)
    }

    fn xpath_based(&self, text: &str, n: NodeRef<'_>, locals: &[String], globals: &[String], functions: &[(String, String, usize)], wrap: bool) -> CResult<Expr> {
        let (st, mut sc) = self.static_context(n);
        sc.globals = globals.to_vec();
        sc.functions = functions.to_vec();
        let ir = read_xpath(text, &st)?;
        let c = Compiler::new(&sc);
        *c.scopes.borrow_mut() = vec![Scope { locals: locals.to_vec(), captures: Vec::new() }];
        let e = c.expr(&ir).map_err(compile_error)?;
        let e = crate::eval::fold_under(e, false, sc.default_collation.as_deref());
        // an included or imported module's expressions have its own static
        // base URI (fn:static-base-uri, a relative fn:doc), and an xml:base
        // in the stylesheet sets an element's (§5.8)
        let e = match &sc.default_collation {
            Some(c) if wrap => Expr::Ext(Arc::new(super::exec::WithCollation { collation: c.clone(), e })),
            _ => e,
        };
        match element_base(n) {
            Some(b) if wrap && b != self.base_of_root && !self.base_of_root.is_empty() => Ok(Expr::Ext(Arc::new(super::exec::WithBase { base: b, e }))),
            _ => Ok(e),
        }
    }

    fn xpath(&self, text: &str, n: NodeRef<'_>, locals: &[String]) -> CResult<Expr> {
        self.xpath_in(text, n, locals, &self.globals, &self.functions)
    }

    fn static_value(&self, text: &str, n: NodeRef<'_>) -> CResult<Vec<AtomicValue>> {
        let names: Vec<String> = self.statics.iter().map(|(n, _)| n.clone()).collect();
        let e = self.xpath_in(text, n, &[], &names, &[])?;
        let d: Dyn<'static> = Dyn::empty();
        for (k, v) in &self.statics {
            d.globals.borrow_mut().insert(k.clone(), v.iter().cloned().map(Item::Atomic).collect());
        }
        self.meter.lend(&d.meter)?;
        let frame = Frame::new(&d);
        let v = e.eval(&Cx::new(Focus::absent(), &frame));
        self.meter.settle(&d.meter);
        crate::funcs::atomize(v?)?.into_iter().map(|i| match i {
            Item::Atomic(a) => Ok(a),
            _ => Err(static_err("XTSE0010", "a static expression's value is not atomic")),
        }).collect()
    }

    fn use_when(&self, n: NodeRef<'_>) -> CResult<bool> {
        let Some(t) = std_attr(n, "use-when") else { return Ok(true) };
        let v: Vec<Item<'static>> = self.static_value(t, n)?.into_iter().map(Item::Atomic).collect();
        crate::funcs::ebv(&v)
    }

    fn static_variable(&mut self, n: NodeRef<'a>) -> CResult<()> {
        let name = self.name_attr(n, "name")?.ok_or_else(|| static_err("XTSE0010", "a static variable without a name"))?;
        let supplied = if is_xsl(n, "param") { self.supplied.iter().find(|(k, _)| *k == name).map(|(_, v)| v.clone()) } else { None };
        let v = match (supplied, plain_attr(n, "select")) {
            (Some(v), _) => v,
            (None, Some(s)) => self.static_value(s, n)?,
            (None, None) => vec![AtomicValue::string("")],
        };
        // another of its name before it in stylesheet tree order: one of lower
        // import precedence (its module is read already) is to be consistent
        // with this one; one of higher keeps its value (XSLT 3.0 §9.6)
        if let Some((_, earlier, w)) = self.static_decls.iter().rev().find(|(k, ..)| *k == name) {
            if !self.decls.iter().any(|d| d.el.is_same(earlier)) {
                return Ok(());
            }
            let identical = |a: &[AtomicValue], b: &[AtomicValue]| a.len() == b.len() && a.iter().zip(b).all(|(x, y)| x.type_name() == y.type_name() && x.string_value() == y.string_value());
            if xsl_local(*earlier) != xsl_local(n) || !identical(w, &v) {
                return Err(static_err("XTSE3450", format!("the static xsl:{} {name} is inconsistent with an earlier one of lower import precedence, in its kind or its value (XSLT 3.0 \u{a7}9.6)", xsl_local(n).unwrap_or_default())));
            }
        }
        self.static_decls.push((name.clone(), n, v.clone()));
        self.statics.retain(|(k, _)| *k != name);
        self.statics.push((name, v));
        Ok(())
    }

    // -----------------------------------------------------------------
    // attributes

    /// Attribute LOCAL of an XSLT element N, its shadow attribute's (§3.13:
    /// `_local', an AVT evaluated statically) when it has one.
    fn attr(&self, n: NodeRef<'_>, local: &str) -> CResult<Option<String>> {
        if let Some(s) = plain_attr(n, &format!("_{local}")) {
            let avt = parse_avt(s)?;
            let mut out = String::new();
            for p in avt {
                match p {
                    Raw::Lit(t) => out.push_str(&t),
                    Raw::Expr(e) => {
                        let v: Vec<Item<'static>> = self.static_value(&e, n)?.into_iter().map(Item::Atomic).collect();
                        out.push_str(&rt::avt_string(&v)?);
                    }
                }
            }
            return Ok(Some(out));
        }
        Ok(plain_attr(n, local).map(str::to_string))
    }

    fn name_attr(&self, n: NodeRef<'_>, local: &str) -> CResult<Option<String>> {
        match self.attr(n, local)? {
            Some(v) => {
                let (u, l) = resolve_qname(n, &v, false)?;
                Ok(Some(wire(&u, &l)))
            }
            None => Ok(None),
        }
    }

    fn expr_attr(&self, n: NodeRef<'_>, local: &str, locals: &[String]) -> CResult<Option<Expr>> {
        match self.attr(n, local)? {
            Some(t) => Ok(Some(self.xpath(&t, n, locals)?)),
            None => Ok(None),
        }
    }

    fn avt_attr(&self, n: NodeRef<'_>, local: &str, locals: &[String]) -> CResult<Option<Avt>> {
        match self.attr(n, local)? {
            Some(t) => Ok(Some(self.avt(&t, n, locals)?)),
            None => Ok(None),
        }
    }

    fn avt(&self, text: &str, n: NodeRef<'_>, locals: &[String]) -> CResult<Avt> {
        let compat = self.static_context(n).1.xpath10;
        let mut out = Vec::new();
        for p in parse_avt(text)? {
            out.push(match p {
                Raw::Lit(t) => AvtPart::Lit(t),
                Raw::Expr(e) if compat => AvtPart::First(self.xpath(&e, n, locals)?),
                Raw::Expr(e) => AvtPart::Expr(self.xpath(&e, n, locals)?),
            });
        }
        Ok(Avt(out))
    }

    fn yes_attr(&self, n: NodeRef<'_>, local: &str, default: bool) -> CResult<bool> {
        match self.attr(n, local)? {
            Some(v) => yes_no(&v, local),
            None => Ok(default),
        }
    }

    /// An `as' attribute's SequenceType, read as `() instance of T' is.
    fn seq_type(&self, n: NodeRef<'_>, local: &str) -> CResult<Option<SeqType>> {
        let Some(t) = self.attr(n, local)? else { return Ok(None) };
        let (st, sc) = self.static_context(n);
        let ir = read_xpath(&format!("() instance of {t}"), &st)?;
        let c = Compiler::new(&sc);
        match c.expr(&ir).map_err(compile_error)? {
            Expr::InstanceOf(_, t) => Ok(Some(t)),
            _ => Err(static_err("XTSE0020", format!("as=\"{t}\" is not a SequenceType"))),
        }
    }

    fn pattern(&self, text: &str, n: NodeRef<'_>) -> CResult<Pattern> {
        let e = self.xpath_based(text, n, &[], &self.globals, &self.functions, false).map_err(|e| if e.code == "XPST0003" { static_err("XTSE0340", format!("{text} is not a pattern")) } else { e })?;
        Pattern::of(e).map_err(compile_error)
    }

    // -----------------------------------------------------------------
    // the children of an element, as a sequence constructor reads them

    /// N's children a sequence constructor holds: elements whose use-when
    /// holds, and text that is not whitespace only (unless xsl:text, or
    /// xml:space="preserve" in scope, keeps it). Comments and PIs go.
    fn kids(&self, n: NodeRef<'a>) -> CResult<Vec<NodeRef<'a>>> {
        let blank = |c: NodeRef<'a>| c.value().unwrap_or("").trim_matches([' ', '\t', '\r', '\n']).is_empty();
        let mut out = Vec::new();
        // the text nodes a comment or a processing instruction divides, one
        // text node once it is removed (XSLT 3.0 §4.3)
        let mut run: Vec<NodeRef<'a>> = Vec::new();
        let end = |run: &mut Vec<NodeRef<'a>>, before: Option<NodeRef<'a>>, out: &mut Vec<NodeRef<'a>>| {
            let kept = run.iter().any(|t| !blank(*t)) || is_xsl(n, "text") || !run.is_empty() && preserve(n) && !before.and_then(xsl_local).is_some_and(|l| matches!(l, "param" | "sort" | "context-item" | "on-completion"));
            if kept {
                out.append(run);
            }
            run.clear();
        };
        for c in n.children() {
            match c.kind() {
                NodeKind::Element => {
                    end(&mut run, Some(c), &mut out);
                    if self.use_when(c)? {
                        out.push(c);
                    }
                }
                NodeKind::Text => run.push(c),
                _ => {}
            }
        }
        end(&mut run, None, &mut out);
        Ok(out)
    }

    /// The sequence constructor of N's children.
    fn body(&self, n: NodeRef<'a>, locals: &mut Vec<String>) -> CResult<Vec<Instr>> {
        let kids = self.kids(n)?;
        self.seq(&kids, locals)
    }

    fn seq(&self, kids: &[NodeRef<'a>], locals: &mut Vec<String>) -> CResult<Vec<Instr>> {
        let conditional = kids.iter().any(|k| is_xsl(*k, "on-empty") || is_xsl(*k, "on-non-empty"));
        let mut out = Vec::new();
        let mut classes = Vec::new();
        for (i, k) in kids.iter().enumerate() {
            if is_xsl(*k, "variable") {
                let name = self.name_attr(*k, "name")?.ok_or_else(|| static_err("XTSE0010", "xsl:variable without a name"))?;
                let ty = self.seq_type(*k, "as")?;
                let value = self.var_value(*k, locals)?;
                locals.push(name);
                let body = self.seq(&kids[i + 1..], locals);
                locals.pop();
                let ins = Instr::Let { value, ty, body: body? };
                if conditional {
                    classes.push((0u8, ins));
                    return Ok(vec![Instr::Conditional(classes)]);
                }
                out.push(ins);
                return Ok(out);
            }
            if is_xsl(*k, "param") || is_xsl(*k, "sort") || is_xsl(*k, "with-param") || is_xsl(*k, "fallback") && !kids.iter().all(|x| is_xsl(*x, "fallback")) {
                // placed where the parent reads them, or ignored
                if is_xsl(*k, "fallback") {
                    continue;
                }
                if is_xsl(*k, "param") {
                    return Err(static_err("XTSE0010", "xsl:param is not allowed here"));
                }
                continue;
            }
            let class = if is_xsl(*k, "on-non-empty") {
                1
            } else if is_xsl(*k, "on-empty") {
                2
            } else {
                0
            };
            let ins = if class > 0 {
                match self.expr_attr(*k, "select", locals)? {
                    Some(e) => Instr::Sequence(e),
                    None => Instr::Block(self.body(*k, locals)?),
                }
            } else {
                self.instr(*k, locals)?
            };
            if conditional {
                classes.push((class, ins));
            } else {
                out.push(ins);
            }
        }
        if conditional {
            return Ok(vec![Instr::Conditional(classes)]);
        }
        Ok(out)
    }

    /// A variable's or parameter's value: select, content, or neither.
    fn var_value(&self, n: NodeRef<'a>, locals: &mut Vec<String>) -> CResult<Value> {
        let kids = self.kids(n)?;
        if let Some(s) = self.expr_attr(n, "select", locals)? {
            if !kids.is_empty() {
                return Err(static_err("XTSE0620", "a variable with both select and content"));
            }
            return Ok(Value::Select(s));
        }
        if kids.is_empty() {
            return Ok(Value::Empty);
        }
        let body = self.seq(&kids, locals)?;
        Ok(Value::Content(body, element_base(n)))
    }

    /// N's error-code attribute with the namespaces in scope on N (cl
    /// plan-0666).
    fn error_code(&self, n: NodeRef<'a>, locals: &mut Vec<String>) -> CResult<super::ir::ErrorCode> {
        Ok(self.avt_attr(n, "error-code", locals)?.map(|a| Box::new((a, namespaces(n)))))
    }

    fn sorts(&self, n: NodeRef<'a>, locals: &mut Vec<String>) -> CResult<Vec<Sort>> {
        let mut out = Vec::new();
        for s in n.children().filter(|c| is_xsl(*c, "sort")) {
            let select = self.expr_attr(s, "select", locals)?;
            let body = if select.is_none() { self.body(s, locals)? } else { Vec::new() };
            let select = if select.is_none() && body.is_empty() { Some(Expr::ContextItem) } else { select };
            out.push(Sort {
                select,
                body,
                order: self.avt_attr(s, "order", locals)?.unwrap_or_else(|| Avt::fixed("ascending")),
                data_type: self.avt_attr(s, "data-type", locals)?,
                case_order: self.avt_attr(s, "case-order", locals)?,
                lang: self.avt_attr(s, "lang", locals)?,
                collation: self.avt_attr(s, "collation", locals)?,
                stable: self.avt_attr(s, "stable", locals)?,
                compat: self.static_context(s).1.xpath10,
                default_collation: inherited(s, "default-collation").is_some(),
                in_force: collation_in_force(s),
            });
        }
        Ok(out)
    }

    fn with_params(&self, n: NodeRef<'a>, locals: &mut Vec<String>) -> CResult<Vec<WithParam>> {
        let mut out: Vec<WithParam> = Vec::new();
        for p in n.children().filter(|c| is_xsl(*c, "with-param")) {
            if !self.use_when(p)? {
                continue;
            }
            let name = self.name_attr(p, "name")?.ok_or_else(|| static_err("XTSE0010", "xsl:with-param without a name"))?;
            if out.iter().any(|w| w.name == name) {
                return Err(static_err("XTSE0670", format!("${name} passed twice")));
            }
            let ty = self.seq_type(p, "as")?;
            let value = self.var_value(p, locals)?;
            let tunnel = self.yes_attr(p, "tunnel", false)?;
            out.push(WithParam { name, value, ty, tunnel });
        }
        Ok(out)
    }

    fn sets(&self, n: NodeRef<'_>, v: Option<&str>) -> CResult<Vec<String>> {
        let mut out = Vec::new();
        for t in v.unwrap_or("").split_whitespace() {
            let (u, l) = resolve_qname(n, t, false)?;
            out.push(wire(&u, &l));
        }
        Ok(out)
    }

    fn mode_ref(&self, n: NodeRef<'_>, v: Option<&str>) -> CResult<ModeRef> {
        let v = match v.map(str::trim) {
            Some("#current") => return Ok(ModeRef::Current),
            Some("#default") | None => self.default_mode(n),
            Some(m) => self.mode_name(n, m)?,
        };
        Ok(ModeRef::Named(self.modes.iter().position(|m| *m == v).ok_or_else(|| static_err("XTSE3085", format!("no mode {v}")))?))
    }

    fn default_mode(&self, n: NodeRef<'_>) -> String {
        match inherited(n, "default-mode").map(str::trim) {
            None | Some("#unnamed") => "#unnamed".to_string(),
            Some(m) => resolve_qname(n, m, false).map(|(u, l)| wire(&u, &l)).unwrap_or_else(|_| "#unnamed".into()),
        }
    }

    fn mode_name(&self, n: NodeRef<'_>, m: &str) -> CResult<String> {
        if m == "#unnamed" {
            return Ok(m.to_string());
        }
        let (u, l) = resolve_qname(n, m, false)?;
        Ok(wire(&u, &l))
    }

    // -----------------------------------------------------------------
    // instructions

    fn instr(&self, n: NodeRef<'a>, locals: &mut Vec<String>) -> CResult<Instr> {
        if n.kind() == NodeKind::Text {
            let t = n.value().unwrap_or("").to_string();
            if expand_text(n) {
                return Ok(Instr::Tvt(self.avt(&t, n.parent().unwrap_or(n), locals)?));
            }
            return Ok(Instr::Text(t));
        }
        let Some(local) = xsl_local(n) else {
            if extension_element(n) {
                let fb: Vec<NodeRef<'a>> = n.children().filter(|c| is_xsl(*c, "fallback")).collect();
                if fb.is_empty() {
                    return Ok(Instr::Fail("XTDE1450".to_string(), format!("the extension instruction {} is not available", n.name().map(|q| q.lexical()).unwrap_or_default())));
                }
                let mut out = Vec::new();
                for f in fb {
                    out.extend(self.body(f, locals)?);
                }
                return Ok(Instr::Block(out));
            }
            return self.literal(n, locals);
        };
        let sel = |c: &Self, locals: &mut Vec<String>| c.expr_attr(n, "select", locals);
        Ok(match local {
            "value-of" => {
                let select = sel(self, locals)?;
                let body = if select.is_none() { self.body(n, locals)? } else { Vec::new() };
                let compat = self.static_context(n).1.xpath10;
                let v = Instr::ValueOf { select, body, separator: self.avt_attr(n, "separator", locals)?, compat };
                if self.yes_attr(n, "disable-output-escaping", false)? { Instr::DisableEscaping(Box::new(v)) } else { v }
            }
            "text" => {
                let t: String = n.children().filter(|c| c.kind() == NodeKind::Text).map(|c| c.value().unwrap_or("").to_string()).collect();
                let v = if expand_text(n) {
                    Instr::Tvt(self.avt(&t, n, locals)?)
                } else {
                    Instr::Text(t)
                };
                if self.yes_attr(n, "disable-output-escaping", false)? { Instr::DisableEscaping(Box::new(v)) } else { v }
            }
            "sequence" => match sel(self, locals)? {
                Some(e) => Instr::Sequence(e),
                None => Instr::Block(self.body(n, locals)?),
            },
            "element" => Instr::Element {
                name: self.avt_attr(n, "name", locals)?.ok_or_else(|| static_err("XTSE0010", "xsl:element without a name"))?,
                namespace: self.avt_attr(n, "namespace", locals)?,
                ns: Arc::new(namespaces(n)),
                sets: self.sets(n, self.attr(n, "use-attribute-sets")?.as_deref())?,
                inherit: self.yes_attr(n, "inherit-namespaces", true)?,
                body: self.body(n, locals)?,
            },
            "attribute" => {
                let select = sel(self, locals)?;
                let body = if select.is_none() { self.body(n, locals)? } else { Vec::new() };
                Instr::Attribute {
                    name: self.avt_attr(n, "name", locals)?.ok_or_else(|| static_err("XTSE0010", "xsl:attribute without a name"))?,
                    namespace: self.avt_attr(n, "namespace", locals)?,
                    ns: Arc::new(namespaces(n)),
                    select,
                    separator: self.avt_attr(n, "separator", locals)?,
                    body,
                }
            }
            "comment" => {
                let select = sel(self, locals)?;
                let body = if select.is_none() { self.body(n, locals)? } else { Vec::new() };
                Instr::Comment { select, body }
            }
            "processing-instruction" | "namespace" => {
                let name = self.avt_attr(n, "name", locals)?.ok_or_else(|| static_err("XTSE0010", format!("xsl:{local} without a name")))?;
                let select = sel(self, locals)?;
                let body = if select.is_none() { self.body(n, locals)? } else { Vec::new() };
                if local == "namespace" {
                    Instr::Namespace { name, select, body }
                } else {
                    Instr::Pi { name, select, body }
                }
            }
            "document" => Instr::Document { body: self.body(n, locals)?, base: n.document().base_uri.clone() },
            "copy" => Instr::Copy {
                select: sel(self, locals)?,
                copy_namespaces: CopyNs { copied: self.yes_attr(n, "copy-namespaces", true)?, inherit: self.yes_attr(n, "inherit-namespaces", true)? },
                sets: self.sets(n, self.attr(n, "use-attribute-sets")?.as_deref())?,
                body: self.body(n, locals)?,
            },
            "copy-of" => Instr::CopyOf { select: sel(self, locals)?.ok_or_else(|| static_err("XTSE0010", "xsl:copy-of without select"))?, copy_namespaces: self.yes_attr(n, "copy-namespaces", true)? },
            "if" => Instr::If(self.expr_attr(n, "test", locals)?.ok_or_else(|| static_err("XTSE0010", "xsl:if without test"))?, self.body(n, locals)?),
            "choose" => {
                let mut whens = Vec::new();
                let mut otherwise = None;
                for k in self.kids(n)? {
                    match xsl_local(k) {
                        Some("when") => whens.push((self.expr_attr(k, "test", locals)?.ok_or_else(|| static_err("XTSE0010", "xsl:when without test"))?, self.body(k, locals)?)),
                        Some("otherwise") => otherwise = Some(self.body(k, locals)?),
                        Some("fallback") => {}
                        _ if k.kind() == NodeKind::Text => {}
                        _ => return Err(static_err("XTSE0010", "xsl:choose holds something other than xsl:when / xsl:otherwise")),
                    }
                }
                if whens.is_empty() {
                    return Err(static_err("XTSE0010", "xsl:choose without xsl:when"));
                }
                Instr::Choose(whens, otherwise)
            }
            "for-each" => Instr::ForEach { select: sel(self, locals)?.ok_or_else(|| static_err("XTSE0010", "xsl:for-each without select"))?, sorts: self.sorts(n, locals)?, body: self.body(n, locals)? },
            "for-each-group" => {
                let select = sel(self, locals)?.ok_or_else(|| static_err("XTSE0010", "xsl:for-each-group without select"))?;
                let by = if let Some(e) = self.expr_attr(n, "group-by", locals)? {
                    GroupBy::By(e)
                } else if let Some(e) = self.expr_attr(n, "group-adjacent", locals)? {
                    GroupBy::Adjacent(e)
                } else if let Some(p) = self.attr(n, "group-starting-with")? {
                    GroupBy::StartingWith(Arc::new(self.pattern(&p, n)?))
                } else if let Some(p) = self.attr(n, "group-ending-with")? {
                    GroupBy::EndingWith(Arc::new(self.pattern(&p, n)?))
                } else {
                    return Err(static_err("XTSE1080", "xsl:for-each-group without a grouping attribute"));
                };
                // a collation is for group-by and group-adjacent alone
                // (XSLT 3.0, XTSE1090; cl plan-0666: until then an unknown
                // one was met at run time)
                if matches!(by, GroupBy::StartingWith(_) | GroupBy::EndingWith(_)) && self.attr(n, "collation")?.is_some() {
                    return Err(static_err("XTSE1090", "xsl:for-each-group has a collation attribute but neither group-by nor group-adjacent"));
                }
                Instr::ForEachGroup { select, by, composite: self.yes_attr(n, "composite", false)?, collation: self.avt_attr(n, "collation", locals)?, sorts: self.sorts(n, locals)?, body: self.body(n, locals)? }
            }
            "apply-templates" => Instr::ApplyTemplates { select: sel(self, locals)?, mode: self.mode_ref(n, self.attr(n, "mode")?.as_deref())?, params: self.with_params(n, locals)?, sorts: self.sorts(n, locals)? },
            "call-template" => {
                let name = self.name_attr(n, "name")?.ok_or_else(|| static_err("XTSE0010", "xsl:call-template without a name"))?;
                let template = *self.named.get(&name).ok_or_else(|| static_err("XTSE0650", format!("no template named {name}")))?;
                Instr::CallTemplate { template, params: self.with_params(n, locals)? }
            }
            "apply-imports" => Instr::ApplyImports { params: self.with_params(n, locals)? },
            "next-match" => Instr::NextMatch { params: self.with_params(n, locals)? },
            "number" => {
                let pat = |a: &str| -> CResult<Option<Arc<Pattern>>> {
                    match self.attr(n, a)? {
                        Some(p) => Ok(Some(Arc::new(self.pattern(&p, n)?))),
                        None => Ok(None),
                    }
                };
                Instr::Number(Box::new(Number {
                    value: self.expr_attr(n, "value", locals)?,
                    select: sel(self, locals)?,
                    level: self.attr(n, "level")?.unwrap_or_else(|| "single".into()),
                    count: pat("count")?,
                    from: pat("from")?,
                    format: self.avt_attr(n, "format", locals)?.unwrap_or_else(|| Avt::fixed("1")),
                    lang: self.avt_attr(n, "lang", locals)?,
                    letter_value: self.avt_attr(n, "letter-value", locals)?,
                    ordinal: self.avt_attr(n, "ordinal", locals)?,
                    grouping_separator: self.avt_attr(n, "grouping-separator", locals)?,
                    grouping_size: self.avt_attr(n, "grouping-size", locals)?,
                    start_at: self.avt_attr(n, "start-at", locals)?,
                    compat: self.static_context(n).1.xpath10,
                }))
            }
            "message" => {
                // both, where it has both (XSLT 3.0 §23.1; cl plan-0737)
                let select = sel(self, locals)?;
                let body = self.body(n, locals)?;
                Instr::Message { select, body, terminate: self.avt_attr(n, "terminate", locals)?.unwrap_or_else(|| Avt::fixed("no")), code: self.error_code(n, locals)? }
            }
            "result-document" => {
                let mut attrs = Vec::new();
                for a in n.attributes() {
                    let Some(q) = a.name() else { continue };
                    if q.namespace.is_none() && !matches!(&*q.local, "use-character-maps" | "href" | "format" | "validation" | "type" | "output-version" | "use-when" | "version" | "exclude-result-prefixes" | "extension-element-prefixes" | "xpath-default-namespace" | "default-collation" | "expand-text" | "default-mode" | "default-validation") {
                        attrs.push((q.local.to_string(), self.avt(a.value().unwrap_or(""), n, locals)?));
                    }
                }
                if let Some(v) = self.attr(n, "output-version")? {
                    attrs.push(("version".into(), self.avt(&v, n, locals)?));
                }
                // a serialization attribute written without curly brackets
                // whose value its parameter cannot take is a static error
                // (XSLT 3.0's XTSE0020: `It is a static error if an attribute
                // (other than an attribute written using curly brackets in a
                // position where an attribute value template is permitted)
                // contains a value that is not one of the permitted values'),
                // as xsl:output's — standalone's excepted, as there (cl
                // plan-0666)
                for (k, a) in &attrs {
                    if let Some(v) = a.as_fixed() {
                        if k != "standalone" {
                            let v = expanded(k, v, &namespaces(n))?;
                            if let Err(e) = override_params(&default_params()?, &[(k.clone(), v)]) {
                                if e.code == "SEPM0016" {
                                    return Err(static_err("XTSE0020", e.message));
                                }
                            }
                        }
                    }
                }
                Instr::ResultDocument { href: self.avt_attr(n, "href", locals)?, format: self.avt_attr(n, "format", locals)?, attrs, maps: self.sets(n, self.attr(n, "use-character-maps")?.as_deref())?, ns: Arc::new(namespaces(n)), body: self.body(n, locals)? }
            }
            "analyze-string" => {
                let mut matching = Vec::new();
                let mut non_matching = Vec::new();
                for k in self.kids(n)? {
                    match xsl_local(k) {
                        Some("matching-substring") => matching = self.body(k, locals)?,
                        Some("non-matching-substring") => non_matching = self.body(k, locals)?,
                        _ => {}
                    }
                }
                Instr::AnalyzeString {
                    select: sel(self, locals)?.ok_or_else(|| static_err("XTSE0010", "xsl:analyze-string without select"))?,
                    regex: self.avt_attr(n, "regex", locals)?.ok_or_else(|| static_err("XTSE0010", "xsl:analyze-string without regex"))?,
                    flags: self.avt_attr(n, "flags", locals)?.unwrap_or_default(),
                    matching,
                    non_matching,
                }
            }
            "try" => {
                let kids = self.kids(n)?;
                let main: Vec<NodeRef<'a>> = kids.iter().copied().filter(|k| !is_xsl(*k, "catch")).collect();
                let body = match sel(self, locals)? {
                    Some(e) => vec![Instr::Sequence(e)],
                    None => self.seq(&main, locals)?,
                };
                let mut catches = Vec::new();
                for k in kids.iter().filter(|k| is_xsl(**k, "catch")) {
                    let tests = self.attr(*k, "errors")?.unwrap_or_else(|| "*".into());
                    let mut ts = Vec::new();
                    for t in tests.split_whitespace() {
                        ts.push(name_test(*k, t)?);
                    }
                    for v in ["code", "description", "value", "module", "line-number", "column-number"] {
                        locals.push(wire(crate::xqeval::ERR_NS, v));
                    }
                    let h = match self.expr_attr(*k, "select", locals) {
                        Ok(Some(e)) => Ok(vec![Instr::Sequence(e)]),
                        Ok(None) => self.body(*k, locals),
                        Err(e) => Err(e),
                    };
                    locals.truncate(locals.len() - 6);
                    catches.push((ts, h?));
                }
                Instr::Try { body, catches }
            }
            "iterate" => {
                let select = sel(self, locals)?.ok_or_else(|| static_err("XTSE0010", "xsl:iterate without select"))?;
                let kids = self.kids(n)?;
                let base = locals.len();
                let mut params = Vec::new();
                let mut names = Vec::new();
                let mut completion = Vec::new();
                let mut rest = Vec::new();
                // XSLT 3.0 §7.2: (xsl:param*, xsl:on-completion?, sequence
                // constructor) — a parameter or xsl:on-completion after the
                // body, or a second xsl:on-completion, is XTSE0010; the XSLT
                // 3.0 drafts put xsl:on-completion last (XT-Speedo
                // map-datemap3-1; cl plan-0729)
                // — raised once the body is read, so that an error in its
                // expressions, earlier in the text, is the one reported
                let mut seen_completion = false;
                let mut misplaced = None;
                for k in kids {
                    if (is_xsl(k, "param") || is_xsl(k, "on-completion")) && !rest.is_empty() {
                        misplaced.get_or_insert_with(|| static_err("XTSE0010", format!("xsl:iterate: xsl:{} after the body (the XSLT 3.0 drafts' place); xsl:on-completion follows the xsl:params and precedes the body, once", xsl_local(k).unwrap_or_default())));
                    }
                    if is_xsl(k, "param") && seen_completion {
                        misplaced.get_or_insert_with(|| static_err("XTSE0010", "xsl:iterate: xsl:param after xsl:on-completion"));
                    }
                    if is_xsl(k, "param") {
                        let name = self.name_attr(k, "name")?.ok_or_else(|| static_err("XTSE0010", "xsl:param without a name"))?;
                        let ty = self.seq_type(k, "as")?;
                        let v = self.var_value(k, locals)?;
                        params.push((v, ty));
                        locals.push(name.clone());
                        names.push(name);
                    } else if is_xsl(k, "on-completion") {
                        if seen_completion {
                            misplaced.get_or_insert_with(|| static_err("XTSE0010", "xsl:iterate: a second xsl:on-completion"));
                        }
                        seen_completion = true;
                        completion = match self.expr_attr(k, "select", locals)? {
                            Some(e) => vec![Instr::Sequence(e)],
                            None => self.body(k, locals)?,
                        };
                    } else {
                        rest.push(k);
                    }
                }
                let body = self.seq(&rest, locals);
                locals.truncate(base);
                let body = body?;
                if let Some(e) = misplaced {
                    return Err(e);
                }
                Instr::Iterate { select, params, names, body, completion }
            }
            "next-iteration" => Instr::NextIteration { params: self.with_params(n, locals)? },
            "break" => {
                let select = sel(self, locals)?;
                let body = if select.is_none() { self.body(n, locals)? } else { Vec::new() };
                Instr::Break { select, body }
            }
            "where-populated" => Instr::WherePopulated(self.body(n, locals)?),
            "on-empty" | "on-non-empty" | "fork" | "fallback" => Instr::Block(self.body(n, locals)?),
            "map" => Instr::Map(self.body(n, locals)?),
            "map-entry" => {
                let key = self.expr_attr(n, "key", locals)?.ok_or_else(|| static_err("XTSE0010", "xsl:map-entry without a key"))?;
                let select = sel(self, locals)?;
                let body = if select.is_none() { self.body(n, locals)? } else { Vec::new() };
                Instr::MapEntry { key, select, body }
            }
            "perform-sort" => {
                let select = sel(self, locals)?;
                let kids: Vec<NodeRef<'a>> = self.kids(n)?.into_iter().filter(|k| !is_xsl(*k, "sort")).collect();
                let body = if select.is_none() { self.seq(&kids, locals)? } else { Vec::new() };
                Instr::PerformSort { select, sorts: self.sorts(n, locals)?, body }
            }
            "source-document" => Instr::SourceDocument { href: self.avt_attr(n, "href", locals)?.ok_or_else(|| static_err("XTSE0010", "xsl:source-document without href"))?, body: self.body(n, locals)?, base: n.document().base_uri.clone().unwrap_or_default(), streamable: self.yes_attr(n, "streamable", false)? },
            "assert" => {
                let select = sel(self, locals)?;
                let body = self.body(n, locals)?;
                Instr::Assert { test: self.expr_attr(n, "test", locals)?.ok_or_else(|| static_err("XTSE0010", "xsl:assert without test"))?, select, body, code: self.error_code(n, locals)? }
            }
            "evaluate" => {
                let xpath = self.expr_attr(n, "xpath", locals)?.ok_or_else(|| static_err("XTSE0010", "xsl:evaluate without xpath"))?;
                Instr::Evaluate(Box::new(Evaluate {
                    xpath,
                    context_item: self.expr_attr(n, "context-item", locals)?,
                    with_params: self.with_params(n, locals)?,
                    namespaces: Arc::new(namespaces(n)),
                    base: n.document().base_uri.clone(),
                    as_type: self.seq_type(n, "as")?,
                    globals: self.globals.clone(),
                    fallback: {
                        let fb: Vec<NodeRef<'a>> = n.children().filter(|c| is_xsl(*c, "fallback")).collect();
                        if fb.is_empty() {
                            None
                        } else {
                            let mut out = Vec::new();
                            for f in fb {
                                out.extend(self.body(f, locals)?);
                            }
                            Some(out)
                        }
                    },
                }))
            }
            "merge" => {
                let mut sources = Vec::new();
                let mut action = Vec::new();
                for k in self.kids(n)? {
                    match xsl_local(k) {
                        Some("merge-source") => {
                            let for_each_item = self.expr_attr(k, "for-each-item", locals)?;
                            let for_each_source = self.expr_attr(k, "for-each-source", locals)?;
                            let select = self.expr_attr(k, "select", locals)?.ok_or_else(|| static_err("XTSE0010", "xsl:merge-source without select"))?;
                            let name = self.attr(k, "name")?;
                            let sort_before = self.yes_attr(k, "sort-before-merge", false)?;
                            let mut keys = Vec::new();
                            for mk in k.children().filter(|c| is_xsl(*c, "merge-key")) {
                                let select = self.expr_attr(mk, "select", locals)?;
                                let body = if select.is_none() { self.body(mk, locals)? } else { Vec::new() };
                                keys.push(Sort {
                                    select: if select.is_none() && body.is_empty() { Some(Expr::ContextItem) } else { select },
                                    body,
                                    order: self.avt_attr(mk, "order", locals)?.unwrap_or_else(|| Avt::fixed("ascending")),
                                    data_type: self.avt_attr(mk, "data-type", locals)?,
                                    case_order: self.avt_attr(mk, "case-order", locals)?,
                                    lang: self.avt_attr(mk, "lang", locals)?,
                                    collation: self.avt_attr(mk, "collation", locals)?,
                                    stable: None,
                                    compat: false,
                                    default_collation: inherited(mk, "default-collation").is_some(),
                                    in_force: collation_in_force(mk),
                                });
                            }
                            sources.push(MergeSource { name, for_each_item, for_each_source, select, sort_before, keys });
                        }
                        Some("merge-action") => action = self.body(k, locals)?,
                        _ => {}
                    }
                }
                if sources.is_empty() {
                    return Err(static_err("XTSE0010", "xsl:merge without xsl:merge-source"));
                }
                let names: Vec<&String> = sources.iter().filter_map(|s| s.name.as_ref()).collect();
                if names.iter().enumerate().any(|(i, a)| names[..i].contains(a)) {
                    return Err(static_err("XTSE3190", "two merge sources with the same name"));
                }
                if sources.iter().any(|s| s.keys.len() != sources[0].keys.len()) {
                    return Err(static_err("XTSE2200", "merge sources with different numbers of merge keys"));
                }
                Instr::Merge(Box::new(Merge { sources, action }))
            }
            "variable" | "param" => return Err(static_err("XTSE0010", format!("xsl:{local} here"))),
            other => {
                // an instruction this processor does not know: forwards-
                // compatible behaviour (§3.10) runs its fallback, else it is
                // an error only if evaluated; otherwise XTSE0010
                let fb: Vec<NodeRef<'a>> = n.children().filter(|c| is_xsl(*c, "fallback")).collect();
                let version = inherited(n, "version").and_then(|v| v.trim().parse::<f64>().ok()).unwrap_or(3.0);
                if !fb.is_empty() {
                    let mut out = Vec::new();
                    for f in fb {
                        out.extend(self.body(f, locals)?);
                    }
                    return Ok(Instr::Block(out));
                }
                if version > 3.0 {
                    return Ok(Instr::Fail("XTDE1450".to_string(), format!("xsl:{other} is not an instruction this processor knows")));
                }
                return Err(static_err("XTSE0010", format!("xsl:{other} is not an instruction")));
            }
        })
    }

    /// A literal result element (§11.1).
    fn literal(&self, n: NodeRef<'a>, locals: &mut Vec<String>) -> CResult<Instr> {
        let mut name = n.name().expect("an element is named").clone();
        let excluded = excluded_namespaces(n)?;
        let mut nss = Vec::new();
        for (p, u) in namespaces(n) {
            if p == "xml" || u == XSL_NS || excluded.contains(&u) {
                continue;
            }
            let (p, u) = self.alias(&p, &u);
            nss.push((p, u));
        }
        if let Some((p, u)) = name.namespace.as_deref().map(|u| self.alias(name.prefix.as_deref().unwrap_or(""), u)) {
            name = QName::new(Some(&u).filter(|u| !u.is_empty()).map(|s| s.as_str()), Some(&p).filter(|p| !p.is_empty()).map(|s| s.as_str()), &name.local);
        }
        let name = Name::of(&name);
        let mut attrs = Vec::new();
        for a in n.attributes() {
            let q = a.name().expect("named").clone();
            if q.namespace.as_deref() == Some(XSL_NS) {
                continue;
            }
            let q = match q.namespace.as_deref() {
                Some(u) => {
                    let (p, u) = self.alias(q.prefix.as_deref().unwrap_or(""), u);
                    QName::new(Some(&u).filter(|u| !u.is_empty()).map(|s| s.as_str()), Some(&p).filter(|p| !p.is_empty()).map(|s| s.as_str()), &q.local)
                }
                None => q,
            };
            attrs.push((Name::of(&q), self.avt(a.value().unwrap_or(""), n, locals)?));
        }
        let sets = self.sets(n, xsl_attr(n, "use-attribute-sets"))?;
        let inherit = match xsl_attr(n, "inherit-namespaces") {
            Some(v) => yes_no(v, "inherit-namespaces")?,
            None => true,
        };
        Ok(Instr::Literal(Box::new(LiteralElement { name, namespaces: nss, attrs, sets, body: self.body(n, locals)?, inherit })))
    }

    /// A namespace as xsl:namespace-alias maps it (§11.1.4).
    fn alias(&self, p: &str, u: &str) -> (String, String) {
        match self.aliases.iter().find(|(s, _, _)| s == u) {
            Some((_, rp, ru)) => (if rp.is_empty() && !p.is_empty() { p.to_string() } else { rp.clone() }, ru.clone()),
            None => (p.to_string(), u.to_string()),
        }
    }

    // -----------------------------------------------------------------
    // declarations

    fn finish(self) -> XdmResult<Arc<Stylesheet>> {
        self.finish_reporting().map(|(sheet, _)| sheet)
    }

    /// The stylesheet, and its streamability report where one was asked for.
    fn finish_reporting(self) -> XdmResult<(Arc<Stylesheet>, Vec<Verdicts>)> {
        let declared: Vec<(NodeRef<'a>, usize)> = self.decls.iter().map(|d| (d.el, d.prec)).collect();
        let found = self.notices(&self.roots, &declared);
        let owed = found.errors.into_iter().next();
        // what asks for a schema-aware processor is refused as that (XSLT 3.0
        // §27.2), whatever else is wrong
        match (self.compiled(found.notices, found.sites), owed) {
            (Err(x), _) if matches!(&*x.code, "XTSE1650" | "XTSE1660") => Err(x),
            (_, Some(e)) => Err(e),
            (r, None) => r,
        }
    }

    fn compiled(mut self, notices: Vec<super::notice::Notice>, sites: Vec<(u64, String)>) -> XdmResult<(Arc<Stylesheet>, Vec<Verdicts>)> {
        // a simplified stylesheet is one template rule for / (§3.8)
        let decls = std::mem::take(&mut self.decls);
        // a top-level element of the user's own is data (§3.7.3), not read
        for el in decls.iter().map(|d| d.el).filter(|el| xsl_local(*el).is_some()).chain(self.simplified.iter().map(|(el, _)| *el)) {
            self.refuse_typed(el)?;
        }
        // pass 1: names
        let mut fns: Vec<(String, String, usize, usize, usize)> = Vec::new();
        let mut template_count = 0usize;
        let mut globals: Vec<(String, usize, usize)> = Vec::new();
        for (i, d) in decls.iter().enumerate() {
            match xsl_local(d.el) {
                Some("template") => {
                    if let Some(name) = self.name_attr(d.el, "name")? {
                        match self.named.get(&name) {
                            Some(&j) if self.template_prec(&decls, j) == d.prec => return Err(static_err("XTSE0660", format!("two templates named {name}"))),
                            Some(&j) if self.template_prec(&decls, j) > d.prec => {}
                            _ => {
                                self.named.insert(name, template_count);
                            }
                        }
                    }
                    for m in self.template_modes(d.el)? {
                        if m != "#all" && !self.modes.contains(&m) {
                            self.modes.push(m);
                        }
                    }
                    template_count += 1;
                }
                Some("mode") => {
                    if let Some(n) = self.attr(d.el, "name")? {
                        let m = self.mode_name(d.el, &n)?;
                        if !self.modes.contains(&m) {
                            self.modes.push(m);
                        }
                    }
                }
                Some("function") => {
                    let name = self.attr(d.el, "name")?.ok_or_else(|| static_err("XTSE0010", "xsl:function without a name"))?;
                    let (u, l) = resolve_qname(d.el, &name, false)?;
                    if u.is_empty() {
                        return Err(static_err("XTSE0740", format!("the function {name} is in no namespace")));
                    }
                    let arity = d.el.children().filter(|c| is_xsl(*c, "param")).count();
                    match fns.iter().position(|(a, b, c, _, _)| *a == u && *b == l && *c == arity) {
                        Some(k) if fns[k].3 == d.prec => return Err(static_err("XTSE0770", format!("two functions {name}#{arity}"))),
                        Some(k) if fns[k].3 < d.prec => fns[k] = (u, l, arity, d.prec, i),
                        Some(_) => {}
                        None => fns.push((u, l, arity, d.prec, i)),
                    }
                }
                Some("variable" | "param") => {
                    let name = self.name_attr(d.el, "name")?.ok_or_else(|| static_err("XTSE0010", "a global variable without a name"))?;
                    match globals.iter().position(|(n, _, _)| *n == name) {
                        Some(k) if globals[k].1 == d.prec => return Err(static_err("XTSE0630", format!("two global variables ${name}"))),
                        Some(k) if globals[k].1 < d.prec => globals[k] = (name, d.prec, i),
                        Some(_) => {}
                        None => globals.push((name, d.prec, i)),
                    }
                }
                Some("namespace-alias") => {
                    let sp = self.attr(d.el, "stylesheet-prefix")?.unwrap_or_default();
                    let rp = self.attr(d.el, "result-prefix")?.unwrap_or_default();
                    let ns = namespaces(d.el);
                    let look = |p: &str| -> CResult<String> {
                        if p == "#default" {
                            return Ok(ns.iter().find(|(q, _)| q.is_empty()).map(|(_, u)| u.clone()).unwrap_or_default());
                        }
                        ns.iter().find(|(q, _)| q == p).map(|(_, u)| u.clone()).ok_or_else(|| static_err("XTSE0812", format!("the prefix {p} is not bound")))
                    };
                    let su = look(&sp)?;
                    let ru = look(&rp)?;
                    self.aliases.push((su, if rp == "#default" { String::new() } else { rp }, ru));
                }
                _ => {}
            }
        }
        if self.simplified.is_some() {
            template_count += 1;
        }
        // a mode only an xsl:apply-templates names has the built-in rules
        let mut named_modes = Vec::new();
        let roots: Vec<NodeRef<'a>> = decls.iter().map(|d| d.el).chain(self.simplified.as_ref().map(|(e, _)| *e)).collect();
        for r in roots {
            for e in std::iter::once(r).chain(r.descendants()) {
                if is_xsl(e, "apply-templates") {
                    if let Some(m) = plain_attr(e, "mode").map(str::trim).filter(|m| !m.starts_with('#')) {
                        named_modes.push(self.mode_name(e, m)?);
                    }
                }
            }
        }
        for m in named_modes {
            if !self.modes.contains(&m) {
                self.modes.push(m);
            }
        }
        self.functions = fns.iter().map(|(u, l, a, _, _)| (u.clone(), l.clone(), *a)).collect();
        self.globals = globals.iter().map(|(n, _, _)| n.clone()).collect();
        let _ = template_count;

        // pass 2: everything compiled
        let mut templates: Vec<Template> = Vec::new();
        let mut pending_rules: Vec<(Vec<String>, Pattern, Option<f64>, usize, usize)> = Vec::new();
        let mut functions = Vec::with_capacity(fns.len());
        for (u, l, _, _, i) in &fns {
            functions.push(self.function(decls[*i].el, u, l)?);
        }
        let mut gl = Vec::new();
        for (_, _, i) in &globals {
            gl.push(self.global(decls[*i].el)?);
        }
        let mut keys = Vec::new();
        let mut outputs: Vec<(Option<String>, usize, Vec<(String, String)>)> = Vec::new();
        let mut char_maps: HashMap<String, (Vec<String>, Vec<(char, String)>)> = HashMap::new();
        let mut strip = Vec::new();
        let mut decimal_formats: Vec<(Option<String>, crate::fmtnum::DecimalFormat)> = Vec::new();
        let mut attribute_sets: HashMap<String, Vec<(Vec<String>, Vec<Instr>)>> = HashMap::new();
        let mut mode_props: HashMap<String, (OnNoMatch, bool)> = HashMap::new();
        let mut accumulators: Vec<Accumulator> = Vec::new();
        for d in &decls {
            let el = d.el;
            match xsl_local(el) {
                Some("template") => {
                    let t = self.template(el, d.prec)?;
                    let idx = templates.len();
                    if let Some(m) = self.attr(el, "match")? {
                        let p = self.pattern(&m, el)?;
                        let priority = match self.attr(el, "priority")? {
                            Some(v) => Some(v.trim().parse::<f64>().map_err(|_| static_err("XTSE0530", format!("priority=\"{v}\"")))?),
                            None => None,
                        };
                        pending_rules.push((self.template_modes(el)?, p, priority, d.prec, idx));
                    } else if self.attr(el, "name")?.is_none() {
                        return Err(static_err("XTSE0500", "xsl:template with neither match nor name"));
                    }
                    templates.push(t);
                }
                Some("key") => {
                    let name = self.name_attr(el, "name")?.ok_or_else(|| static_err("XTSE0010", "xsl:key without a name"))?;
                    let m = self.attr(el, "match")?.ok_or_else(|| static_err("XTSE0010", "xsl:key without match"))?;
                    let pattern = Arc::new(self.pattern(&m, el)?);
                    let value = match self.expr_attr(el, "use", &[])? {
                        Some(e) => Value::Select(e),
                        None => match self.var_value(el, &mut Vec::new())? {
                            Value::Content(b, base) => Value::Content(b, base),
                            _ => return Err(static_err("XTSE1205", "xsl:key with neither use nor content")),
                        },
                    };
                    keys.push(Key { name, pattern, value, composite: self.yes_attr(el, "composite", false)? });
                }
                Some("output") => {
                    let name = self.name_attr(el, "name")?;
                    let mut pairs = Vec::new();
                    for a in el.attributes() {
                        let Some(q) = a.name() else { continue };
                        if q.namespace.is_some() || matches!(&*q.local, "name" | "use-when" | "version" | "exclude-result-prefixes" | "extension-element-prefixes" | "xpath-default-namespace") && &*q.local != "version" {
                            continue;
                        }
                        let v = a.value().unwrap_or("").to_string();
                        let v = match &*q.local {
                            "cdata-section-elements" | "suppress-indentation" => {
                                let mut out = Vec::new();
                                for t in v.split_whitespace() {
                                    let (u, l) = resolve_qname(el, t, true)?;
                                    out.push(format!("Q{{{u}}}{l}"));
                                }
                                out.join(" ")
                            }
                            "method" => {
                                let t = v.trim();
                                if t.contains(':') {
                                    let (u, l) = resolve_qname(el, t, false)?;
                                    format!("Q{{{u}}}{l}")
                                } else {
                                    t.to_string()
                                }
                            }
                            "use-character-maps" => {
                                let mut out = Vec::new();
                                for t in v.split_whitespace() {
                                    let (u, l) = resolve_qname(el, t, false)?;
                                    out.push(wire(&u, &l));
                                }
                                out.join(" ")
                            }
                            _ => v,
                        };
                        pairs.push((q.local.to_string(), v));
                    }
                    outputs.push((name, d.prec, pairs));
                }
                Some("character-map") => {
                    let name = self.name_attr(el, "name")?.ok_or_else(|| static_err("XTSE0010", "xsl:character-map without a name"))?;
                    let uses = self.sets(el, self.attr(el, "use-character-maps")?.as_deref())?;
                    let mut map = Vec::new();
                    for oc in el.children().filter(|c| is_xsl(*c, "output-character")) {
                        let ch = self.attr(oc, "character")?.unwrap_or_default();
                        let mut cs = ch.chars();
                        let (Some(c), None) = (cs.next(), cs.next()) else { return Err(static_err("XTSE0020", "xsl:output-character's character is not one character")) };
                        map.push((c, self.attr(oc, "string")?.unwrap_or_default()));
                    }
                    char_maps.insert(name, (uses, map));
                }
                Some(l @ ("strip-space" | "preserve-space")) => {
                    for t in self.attr(el, "elements")?.unwrap_or_default().split_whitespace() {
                        let (test, pr) = strip_test(el, t)?;
                        strip.push(rt::StripRule { strip: l == "strip-space", test, priority: d.prec as f64 * 4.0 + pr });
                    }
                }
                Some("decimal-format") => {
                    let name = match self.attr(el, "name")? {
                        Some(n) => {
                            let (u, l) = resolve_qname(el, &n, false)?;
                            Some(format!("Q{{{u}}}{l}"))
                        }
                        None => None,
                    };
                    let mut props = Vec::new();
                    for a in el.attributes() {
                        let Some(q) = a.name() else { continue };
                        if q.namespace.is_none() && &*q.local != "name" {
                            props.push((q.local.to_string(), a.value().unwrap_or("").to_string()));
                        }
                    }
                    decimal_formats.retain(|(n, _)| *n != name);
                    decimal_formats.push((name, crate::fmtnum::DecimalFormat::with(&props)));
                }
                Some("attribute-set") => {
                    let name = self.name_attr(el, "name")?.ok_or_else(|| static_err("XTSE0010", "xsl:attribute-set without a name"))?;
                    let uses = self.sets(el, self.attr(el, "use-attribute-sets")?.as_deref())?;
                    let mut body = Vec::new();
                    let mut locals = Vec::new();
                    for k in self.kids(el)? {
                        if is_xsl(k, "attribute") {
                            body.push(self.instr(k, &mut locals)?);
                        }
                    }
                    attribute_sets.entry(name).or_default().push((uses, body));
                }
                Some("mode") => {
                    let name = match self.attr(el, "name")? {
                        Some(n) => self.mode_name(el, &n)?,
                        None => "#unnamed".to_string(),
                    };
                    let onm = match self.attr(el, "on-no-match")?.as_deref().map(str::trim) {
                        None => OnNoMatch::Default,
                        Some("text-only-copy") => OnNoMatch::TextOnlyCopy,
                        Some("shallow-copy") => OnNoMatch::ShallowCopy,
                        Some("deep-copy") => OnNoMatch::DeepCopy,
                        Some("shallow-skip") => OnNoMatch::ShallowSkip,
                        Some("deep-skip") => OnNoMatch::DeepSkip,
                        Some("fail") => OnNoMatch::Fail,
                        Some(o) => return Err(static_err("XTSE0020", format!("on-no-match=\"{o}\""))),
                    };
                    let fail = self.attr(el, "on-multiple-match")?.as_deref().map(str::trim) == Some("fail");
                    mode_props.insert(name, (onm, fail));
                }
                Some("accumulator") => {
                    let name = self.name_attr(el, "name")?.ok_or_else(|| static_err("XTSE0010", "xsl:accumulator without a name"))?;
                    let initial = self.expr_attr(el, "initial-value", &[])?.ok_or_else(|| static_err("XTSE0010", "xsl:accumulator without initial-value"))?;
                    let ty = self.seq_type(el, "as")?;
                    let mut rules: Vec<(usize, f64, usize, AccumulatorRule)> = Vec::new();
                    for (k, r) in self.kids(el)?.into_iter().filter(|k| is_xsl(*k, "accumulator-rule")).enumerate() {
                        let m = self.attr(r, "match")?.ok_or_else(|| static_err("XTSE0010", "xsl:accumulator-rule without match"))?;
                        let pattern = self.pattern(&m, r)?;
                        let priority = pattern.alternatives_priority();
                        let end = match self.attr(r, "phase")?.as_deref().map(str::trim) {
                            None | Some("start") => false,
                            Some("end") => true,
                            Some(o) => return Err(static_err("XTSE0020", format!("phase=\"{o}\""))),
                        };
                        let mut locals = vec!["value".to_string()];
                        let value = match self.expr_attr(r, "select", &locals)? {
                            Some(e) => Value::Select(e),
                            None => match self.var_value(r, &mut locals)? {
                                Value::Content(b, base) => Value::Content(b, base),
                                _ => Value::Empty,
                            },
                        };
                        rules.push((d.prec, priority, k, AccumulatorRule { pattern: Arc::new(pattern), end, value }));
                    }
                    rules.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal)).then(a.2.cmp(&b.2)));
                    accumulators.retain(|x: &Accumulator| x.name != name);
                    accumulators.push(Accumulator { name, initial, ty, rules: rules.into_iter().map(|r| r.3).collect() });
                }
                Some("global-context-item" | "context-item" | "expose" | "use-package" | "import" | "include" | "function" | "variable" | "param" | "namespace-alias") => {}
                Some(other) => {
                    let version = inherited(el, "version").and_then(|v| v.trim().parse::<f64>().ok()).unwrap_or(3.0);
                    if version <= 3.0 {
                        return Err(static_err("XTSE0010", format!("xsl:{other} is not a declaration")));
                    }
                }
                None => {
                    if el.name().is_some_and(|q| q.namespace.is_none()) {
                        return Err(static_err("XTSE0130", "a top-level element in no namespace"));
                    }
                }
            }
        }
        self.conflicting_modes(&decls)?;
        // what is declared streamable is guaranteed-streamable, or refused
        // (XSLT 3.0 §19.10; cl plan-0699), once every component has compiled
        {
            let sheet = streamable::Sheet { decls: &decls, functions: fns.iter().map(|(u, l, _, _, i)| (u.clone(), l.clone(), *i)).collect(), simplified: self.simplified.as_ref().map(|(e, _)| *e) };
            if self.report.is_some() {
                self.report = Some(self.report_streamability(&sheet)?);
            } else {
                self.check_streamability(&sheet)?;
            }
        }
        if let Some((el, base)) = self.simplified.take() {
            let mut locals = Vec::new();
            let lit = self.literal(el, &mut locals)?;
            let idx = templates.len();
            templates.push(Template { name: None, params: Vec::new(), body: vec![lit], ty: None, precedence: self.prec, context_required: false });
            pending_rules.push((vec!["#unnamed".into()], Pattern::Path(super::pattern::PathPat { start: super::pattern::Start::Root, steps: Vec::new() }), Some(-0.5), self.prec, idx));
            let _ = base;
        }
        // the modes, their rules in conflict-resolution order
        let streamable_modes = self.streamable_modes(&decls)?;
        let streams = !streamable_modes.is_empty() || decls.iter().any(|d| d.el.descendants().into_iter().any(|k| (is_xsl(k, "source-document") || is_xsl(k, "merge-source")) && self.yes_attr(k, "streamable", false).unwrap_or(false)));
        let mut modes: Vec<Mode> = self.modes.iter().map(|m| {
            let (on_no_match, fail_on_multiple) = mode_props.get(m).copied().unwrap_or((OnNoMatch::Default, false));
            Mode { name: m.clone(), rules: Vec::new(), index: Default::default(), on_no_match, fail_on_multiple, streamable: streamable_modes.contains(m) }
        }).collect();
        for (k, (ms, pattern, priority, prec, template)) in pending_rules.into_iter().enumerate() {
            let alts: Vec<(Pattern, f64)> = match priority {
                Some(p) => pattern.alternatives().into_iter().map(|a| (a, p)).collect(),
                None => pattern.alternatives().into_iter().map(|a| {
                    let pr = a.default_priority();
                    (a, pr)
                }).collect(),
            };
            let alts: Vec<(Arc<Pattern>, f64)> = alts.into_iter().map(|(a, p)| (Arc::new(a), p)).collect();
            let targets: Vec<usize> = if ms.iter().any(|m| m == "#all") { (0..modes.len()).collect() } else { ms.iter().filter_map(|m| modes.iter().position(|x| x.name == *m)).collect() };
            for t in targets {
                for (j, (a, p)) in alts.iter().enumerate() {
                    modes[t].rules.push(Rule { pattern: Arc::clone(a), priority: *p, precedence: prec, order: k * 1000 + j, template });
                }
            }
        }
        for m in &mut modes {
            m.rules.sort_by(|a, b| b.precedence.cmp(&a.precedence).then(b.priority.partial_cmp(&a.priority).unwrap_or(std::cmp::Ordering::Equal)).then(b.order.cmp(&a.order)));
            // filed once the order is final (cl plan-0645)
            m.index = super::ir::RuleIndex::of(&m.rules);
        }
        // the outputs, merged by name in precedence order
        outputs.sort_by_key(|(_, p, _)| *p);
        let mut merged: Vec<(Option<String>, Vec<(String, String)>)> = Vec::new();
        for (n, _, pairs) in outputs {
            match merged.iter_mut().find(|(m, _)| *m == n) {
                Some((_, ps)) => {
                    for (k, v) in pairs {
                        // the union of the names, the maps one after the
                        // other; of the rest, the highest (XSLT 3.0 §26)
                        let before = ps.iter().position(|(x, _)| *x == k).map(|i| ps.remove(i).1).filter(|_| matches!(k.as_str(), "cdata-section-elements" | "suppress-indentation" | "use-character-maps"));
                        let v = before.map_or_else(|| v.clone(), |b| format!("{b} {v}"));
                        ps.push((k, v));
                    }
                }
                None => merged.push((n, pairs)),
            }
        }
        let resolve_maps = |names: &str| -> CResult<Vec<(char, String)>> {
            let mut out = Vec::new();
            fn add(n: &str, maps: &HashMap<String, (Vec<String>, Vec<(char, String)>)>, out: &mut Vec<(char, String)>, depth: usize) -> CResult<()> {
                let (uses, m) = maps.get(n).ok_or_else(|| static_err("XTSE1590", format!("no character map {n}")))?;
                if depth > 32 {
                    return Err(static_err("XTSE1600", "a character map uses itself"));
                }
                for u in uses {
                    add(u, maps, out, depth + 1)?;
                }
                for (c, s) in m {
                    out.retain(|(x, _)| x != c);
                    out.push((*c, s.clone()));
                }
                Ok(())
            }
            for n in names.split_whitespace() {
                add(n, &char_maps, &mut out, 0)?;
            }
            Ok(out)
        };
        let params_of = |pairs: &[(String, String)]| -> CResult<crate::serfn::Params> {
            let maps = pairs.iter().find(|(k, _)| k == "use-character-maps").map(|(_, v)| v.clone());
            // an xsl:output attribute's value that its serialization
            // parameter cannot take is the stylesheet's static error,
            // XTSE0020 (`a value that is not one of the permitted values for
            // that attribute'), not the serializer's SEPM0016 (cl plan-0666)
            // — but standalone's, where the W3C case output-0282a accepts
            // either and the CL engine answers SEPM0016
            let mut p = override_params(&default_params()?, pairs).map_err(|e| if e.code == "SEPM0016" && !e.message.starts_with("output:standalone ") { XdmError::new("XTSE0020", e.message) } else { e })?;
            if let Some(m) = maps {
                p.character_map = resolve_maps(&m)?;
            }
            Ok(p)
        };
        let mut output = default_params()?;
        let mut named_outputs = HashMap::new();
        for (n, pairs) in &merged {
            match n {
                None => output = params_of(pairs)?,
                Some(n) => {
                    named_outputs.insert(n.clone(), params_of(pairs)?);
                }
            }
        }
        let default_mode = match self.root {
            Some(r) => {
                let m = self.default_mode(r);
                modes.iter().position(|x| x.name == m).unwrap_or(0)
            }
            None => 0,
        };
        let root_ns = self.decls_root_namespaces(&decls);
        let report = self.report.take().unwrap_or_default();
        Ok((Arc::new(Stylesheet {
            notices,
            sites,
            templates,
            named: self.named.clone(),
            modes,
            default_mode,
            functions: Arc::new(functions),
            globals: gl,
            keys,
            output,
            outputs: named_outputs,
            character_maps: char_maps.keys().map(|k| Ok((k.clone(), resolve_maps(k)?))).collect::<CResult<_>>()?,
            strip,
            decimal_formats,
            attribute_sets,
            base: self.base_of_root.clone(),
            namespaces: root_ns,
            default_collation: None,
            modules: self.modules_loaded.clone(),
            method_declared: merged.iter().any(|(n, pairs)| n.is_none() && pairs.iter().any(|(k, _)| k == "method")),
            accumulators,
            streams,
        }), report))
    }

    /// Two xsl:mode declarations of one mode and import precedence that give
    /// an attribute different values, none of a higher precedence giving it
    /// one (XSLT 3.0 §6.6.1, XTSE0545; cl plan-0699: a mode's streamable
    /// among them, which must be one before it can be guaranteed).
    fn conflicting_modes(&self, decls: &[Decl<'a>]) -> CResult<()> {
        let mut given: HashMap<(String, &str), (usize, String)> = HashMap::new();
        let mut clash: HashMap<(String, &str), usize> = HashMap::new();
        for d in decls.iter().filter(|d| is_xsl(d.el, "mode")) {
            let mode = match self.attr(d.el, "name")? {
                Some(n) => self.mode_name(d.el, &n)?,
                None => "#unnamed".to_string(),
            };
            for a in ["streamable", "on-no-match", "on-multiple-match", "warning-on-no-match", "warning-on-multiple-match", "typed", "visibility"] {
                let Some(v) = self.attr(d.el, a)? else { continue };
                let v = yes_no(&v, a).map_or(v.trim().to_string(), |b| b.to_string());
                let key = (mode.clone(), a);
                match given.get(&key) {
                    Some((p, w)) if *p == d.prec && *w != v => {
                        clash.insert(key, d.prec);
                    }
                    Some((p, _)) if *p >= d.prec => {}
                    _ => {
                        given.insert(key, (d.prec, v));
                    }
                }
            }
        }
        match clash.iter().find(|(k, p)| given[*k].0 == **p) {
            Some(((mode, a), _)) => Err(static_err("XTSE0545", format!("two xsl:mode declarations of {mode} give {a} different values"))),
            None => Ok(()),
        }
    }

    fn decls_root_namespaces(&self, decls: &[Decl<'a>]) -> Vec<(String, String)> {
        decls.first().and_then(|d| d.el.parent()).map(namespaces).unwrap_or_default()
    }

    fn template_prec(&self, decls: &[Decl<'a>], index: usize) -> usize {
        decls.iter().filter(|d| is_xsl(d.el, "template")).nth(index).map(|d| d.prec).unwrap_or(0)
    }

    fn template_modes(&self, el: NodeRef<'_>) -> CResult<Vec<String>> {
        match self.attr(el, "mode")? {
            None => Ok(vec![self.default_mode(el)]),
            Some(v) => {
                let mut out = Vec::new();
                for t in v.split_whitespace() {
                    out.push(match t {
                        "#default" => self.default_mode(el),
                        "#all" => "#all".to_string(),
                        m => self.mode_name(el, m)?,
                    });
                }
                Ok(out)
            }
        }
    }

    /// A template's parameters (its first locals) and body.
    fn params(&self, el: NodeRef<'a>, locals: &mut Vec<String>) -> CResult<Vec<Param>> {
        let mut params = Vec::new();
        for p in self.kids(el)?.into_iter().filter(|k| is_xsl(*k, "param")) {
            let name = self.name_attr(p, "name")?.ok_or_else(|| static_err("XTSE0010", "xsl:param without a name"))?;
            if locals.contains(&name) {
                return Err(static_err("XTSE0580", format!("two parameters ${name}")));
            }
            let ty = self.seq_type(p, "as")?;
            let value = self.var_value(p, locals)?;
            let required = self.yes_attr(p, "required", false)?;
            let tunnel = self.yes_attr(p, "tunnel", false)?;
            params.push(Param { name: name.clone(), ty, value, required, tunnel });
            locals.push(name);
        }
        Ok(params)
    }

    fn template(&self, el: NodeRef<'a>, prec: usize) -> CResult<Template> {
        let mut locals = Vec::new();
        let params = self.params(el, &mut locals)?;
        let kids: Vec<NodeRef<'a>> = self.kids(el)?.into_iter().filter(|k| !is_xsl(*k, "param") && !is_xsl(*k, "context-item")).collect();
        let body = self.seq(&kids, &mut locals)?;
        let mut context_required = false;
        for ci in self.kids(el)?.into_iter().filter(|k| is_xsl(*k, "context-item")) {
            context_required |= self.attr(ci, "use")?.is_some_and(|u| u.trim() == "required");
        }
        Ok(Template { name: self.name_attr(el, "name")?, params, body, ty: self.seq_type(el, "as")?, precedence: prec, context_required })
    }

    fn function(&self, el: NodeRef<'a>, uri: &str, local: &str) -> CResult<UserFn> {
        let mut locals = Vec::new();
        let mut params = Vec::new();
        for p in self.kids(el)?.into_iter().filter(|k| is_xsl(*k, "param")) {
            let name = self.name_attr(p, "name")?.ok_or_else(|| static_err("XTSE0010", "xsl:param without a name"))?;
            params.push((name.clone(), self.seq_type(p, "as")?));
            locals.push(name);
        }
        let kids: Vec<NodeRef<'a>> = self.kids(el)?.into_iter().filter(|k| !is_xsl(*k, "param")).collect();
        let body = self.seq(&kids, &mut locals)?;
        // its calls in tail position run in its place (cl plan-0729 H1), but
        // not a streamable function's, whose body the streaming analysis reads
        let body = if self.attr(el, "streamability")?.is_some() { body } else { tail_body(body) };
        let f = crate::plan::InlineFn { params, result: self.seq_type(el, "as")?, body: Expr::Ext(Arc::new(SeqCtorExpr { body, tree: None })), captures: Vec::new(), updating: false };
        let prefix = self.attr(el, "name")?.and_then(|n| n.split_once(':').map(|(p, _)| p.to_string()));
        Ok(UserFn { uri: uri.to_string(), prefix, local: local.to_string(), f: Arc::new(f) })
    }

    /// A global variable or parameter: its value as the expression the
    /// plan's dynamic context evaluates when it is first read (a content's
    /// constructor wrapped, the declared type's conversion around it).
    fn global(&self, el: NodeRef<'a>) -> CResult<Global> {
        let name = self.name_attr(el, "name")?.expect("named in pass 1");
        let ty = self.seq_type(el, "as")?;
        let param = is_xsl(el, "param");
        let required = param && self.yes_attr(el, "required", false)?;
        let mut empty = false;
        // a static parameter's value is the one the caller gave the compiler,
        // in the run as in the static expressions (XSLT 3.0 §9.5)
        let given = if param && self.yes_attr(el, "static", false)? { self.supplied.iter().find(|(k, _)| *k == name).and_then(|(_, v)| v.iter().map(crate::plan::Frozen::freeze).collect::<Option<Vec<_>>>()) } else { None };
        let required = required && given.is_none();
        let e = if let Some(v) = given {
            Expr::Const(v)
        } else if required {
            Expr::Ext(Arc::new(Required(name.clone())))
        } else {
            match self.var_value(el, &mut Vec::new())? {
                // a global variable `is visible everywhere (except within its
                // own declaration...)' (XSLT 3.0's definition): its own
                // name in its select names no variable, XPST0008 — the CL
                // engine's code, which the W3C cases error-0640b and
                // variable-0120 accept (cl plan-0666; until then route A met
                // it as a circularity at run time)
                Value::Select(e) if e.mentions_global(&name) => return Err(static_err("XPST0008", format!("the variable ${name} is not in scope within its own declaration"))),
                Value::Select(e) => e,
                Value::Content(body, base) => Expr::Ext(Arc::new(SeqCtorExpr { body, tree: if ty.is_some() { None } else { Some(base) } })),
                Value::Empty => {
                    empty = true;
                    if ty.is_some() {
                        Expr::Empty
                    } else {
                        Expr::Const(vec![crate::plan::Frozen::Str("".into(), xdm::value::StrType::Str)])
                    }
                }
            }
        };
        let expr = match &ty {
            // a parameter with no select and no content whose type the
            // empty sequence does not satisfy is implicitly mandatory
            // (XSLT 3.0, XTDE0700); a parameter's value otherwise XTTE0590,
            // a variable's XTTE0570 (cl plan-0666)
            Some(t) => Expr::Ext(Arc::new(Coerced { e, ty: t.clone(), code: if param && empty { "XTDE0700" } else if param { "XTTE0590" } else { "XTTE0570" } })),
            None => e,
        };
        Ok(Global { name, expr, ty, param, required })
    }
}

const CODEPOINT: &str = "http://www.w3.org/2005/xpath-functions/collation/codepoint";

/// The default collation in force on N (§3.7.1): the first URI of its
/// inherited [xsl:]default-collation this kernel recognises, None for the
/// codepoint collation or none recognised.
fn collation_in_force(n: NodeRef<'_>) -> Option<String> {
    let v = inherited(n, "default-collation")?;
    let c = v.split_whitespace().find(|u| *u == CODEPOINT || xdm::collation::parse_uri(u).is_ok_and(|c| c.is_some()))?;
    (c != CODEPOINT).then(|| c.to_string())
}

/// N's base URI: its module's, with every xml:base on it and its ancestors
/// resolved in turn (XML Base, §5.8).
fn element_base(n: NodeRef<'_>) -> Option<String> {
    let mut bases = Vec::new();
    let mut c = Some(n);
    while let Some(e) = c {
        if let Some(v) = e.attributes().find(|a| a.name().is_some_and(|q| q.namespace.as_deref() == Some(crate::plan::XML_NS) && &*q.local == "base")).and_then(|a| a.value()) {
            bases.push(v.to_string());
        }
        c = e.parent();
    }
    let mut b = n.document().base_uri.clone()?;
    for x in bases.into_iter().rev() {
        b = rt::resolve_reference(&x, &b);
    }
    Some(b)
}

/// xml:space="preserve" in scope on N (§4.3).
fn preserve(n: NodeRef<'_>) -> bool {
    let mut c = Some(n);
    while let Some(e) = c {
        if let Some(v) = e.attributes().find(|a| a.name().is_some_and(|q| q.namespace.as_deref() == Some(crate::plan::XML_NS) && &*q.local == "space")).and_then(|a| a.value()) {
            return v.trim() == "preserve";
        }
        c = e.parent();
    }
    false
}

/// Is a text node in an expand-text="yes" scope (§5.6.2)?
fn expand_text(n: NodeRef<'_>) -> bool {
    let start = if n.kind() == NodeKind::Text { n.parent() } else { Some(n) };
    match start.and_then(|p| inherited(p, "expand-text")) {
        Some(v) => matches!(v.trim(), "yes" | "true" | "1"),
        None => false,
    }
}

/// The namespace URIs [xsl:]exclude-result-prefixes and
/// [xsl:]extension-element-prefixes exclude on N (§11.1.3), from N and its
/// ancestors.
fn excluded_namespaces(n: NodeRef<'_>) -> CResult<Vec<String>> {
    let ns = namespaces(n);
    let mut out = Vec::new();
    let mut c = Some(n);
    while let Some(e) = c {
        if e.kind() == NodeKind::Element {
            for a in ["exclude-result-prefixes", "extension-element-prefixes"] {
                if let Some(v) = std_attr(e, a) {
                    for t in v.split_whitespace() {
                        match t {
                            "#all" => out.extend(namespaces(e).into_iter().map(|(_, u)| u)),
                            "#default" => out.extend(ns.iter().filter(|(p, _)| p.is_empty()).map(|(_, u)| u.clone())),
                            p => match namespaces(e).into_iter().find(|(q, _)| q == p) {
                                Some((_, u)) => out.push(u),
                                None => return Err(static_err("XTSE0808", format!("the prefix {p} is not bound"))),
                            },
                        }
                    }
                }
            }
        }
        c = e.parent();
    }
    Ok(out)
}

/// Is N an extension instruction (in a namespace an ancestor's
/// [xsl:]extension-element-prefixes names)?
fn extension_element(n: NodeRef<'_>) -> bool {
    let Some(u) = n.name().and_then(|q| q.namespace.as_deref()) else { return false };
    let mut c = Some(n);
    while let Some(e) = c {
        if e.kind() == NodeKind::Element {
            if let Some(v) = std_attr(e, "extension-element-prefixes") {
                for t in v.split_whitespace() {
                    let p = if t == "#default" { "" } else { t };
                    if namespaces(e).iter().any(|(q, x)| q == p && x == u) {
                        return true;
                    }
                }
            }
        }
        c = e.parent();
    }
    false
}

/// A catch clause's name test (§8.3): `*', `p:*', `*:l', a QName.
fn name_test(n: NodeRef<'_>, t: &str) -> CResult<(Option<String>, Option<String>)> {
    if t == "*" {
        return Ok((None, None));
    }
    if let Some(l) = t.strip_prefix("*:") {
        return Ok((None, Some(l.to_string())));
    }
    if let Some(p) = t.strip_suffix(":*") {
        if let Some(u) = p.strip_prefix("Q{").and_then(|r| r.strip_suffix('}')) {
            return Ok((Some(u.to_string()), None));
        }
        let (u, _) = resolve_qname(n, &format!("{p}:x"), false)?;
        return Ok((Some(u), None));
    }
    let (u, l) = resolve_qname(n, t, false)?;
    Ok((Some(u), Some(l)))
}

/// An xsl:strip-space / xsl:preserve-space name test and its priority.
fn strip_test(n: NodeRef<'_>, t: &str) -> CResult<(rt::NameTest, f64)> {
    let leak = |s: String| -> &'static str { Box::leak(s.into_boxed_str()) };
    if t == "*" {
        return Ok((rt::NameTest::Any, -0.5));
    }
    if let Some(l) = t.strip_prefix("*:") {
        return Ok((rt::NameTest::LocalAny(leak(l.to_string())), -0.25));
    }
    if let Some(p) = t.strip_suffix(":*") {
        let (u, _) = resolve_qname(n, &format!("{p}:x"), false)?;
        return Ok((rt::NameTest::Namespace(leak(u)), -0.25));
    }
    let (u, l) = resolve_qname(n, t, true)?;
    if u.is_empty() {
        Ok((rt::NameTest::Local(leak(l)), 0.0))
    } else {
        Ok((rt::NameTest::Q(leak(u), leak(l)), 0.0))
    }
}

/// The serialization parameters of an xsl:output with no attributes.
pub fn default_params() -> XdmResult<crate::serfn::Params> {
    let mut p = crate::serfn::declared_params(&[])?;
    p.xslt = true;
    Ok(p)
}

/// BASE's parameters with PAIRS (xsl:output's or xsl:result-document's
/// attributes) over them.
pub fn override_params(base: &crate::serfn::Params, pairs: &[(String, String)]) -> XdmResult<crate::serfn::Params> {
    let pairs: Vec<(String, String)> = pairs.iter().filter(|(k, _)| k != "use-character-maps").cloned().collect();
    let mut p = crate::serfn::declared_onto(base, &pairs)?;
    // XSLT 3.0 §25.1, §26: the parameter is absent; the names are a union
    p.item_separator = p.item_separator.filter(|s| s != "#absent");
    p.doctype_public = p.doctype_public.filter(|s| !s.is_empty());
    p.doctype_system = p.doctype_system.filter(|s| !s.is_empty());
    for (k, names, above) in [("cdata-section-elements", &base.cdata, &mut p.cdata), ("suppress-indentation", &base.suppress, &mut p.suppress)] {
        if pairs.iter().any(|(n, _)| n == k) {
            above.extend(names.iter().cloned());
        }
    }
    Ok(p)
}

/// V, the value of the serialization attribute K, its lexical QNames made
/// EQNames by NS, the namespaces in scope where it stands (XSLT 3.0 §25.1).
pub(super) fn expanded(k: &str, v: String, ns: &[(String, String)]) -> XdmResult<String> {
    let default = match k {
        "cdata-section-elements" | "suppress-indentation" => true,
        "method" if v.contains(':') && !v.trim().starts_with("Q{") => false,
        _ => return Ok(v),
    };
    let mut out = Vec::new();
    for t in v.split_whitespace() {
        let name = match t.split_once(':') {
            _ if t.starts_with("Q{") => t.to_string(),
            Some((p, l)) => {
                let u = ns.iter().find(|(q, _)| q == p).map(|(_, u)| u).ok_or_else(|| XdmError::new("XTSE0280", format!("the prefix {p} of {t} is not bound")))?;
                format!("Q{{{u}}}{l}")
            }
            None => match ns.iter().find(|(q, _)| default && q.is_empty()) {
                Some((_, u)) => format!("Q{{{u}}}{t}"),
                None => t.to_string(),
            },
        };
        out.push(name);
    }
    Ok(out.join(" "))
}

/// An AVT's parts as written.
enum Raw {
    Lit(String),
    Expr(String),
}

/// An attribute value template split (§5.6.1): `{{' and `}}' are braces;
/// an expression runs to its matching `}', past string literals and
/// nested braces. XTSE0350 for a lone `}' or an unclosed `{'.
fn parse_avt(s: &str) -> CResult<Vec<Raw>> {
    let cs: Vec<char> = s.chars().collect();
    let mut out = Vec::new();
    let mut lit = String::new();
    let mut i = 0;
    while i < cs.len() {
        let c = cs[i];
        if c == '{' {
            if cs.get(i + 1) == Some(&'{') {
                lit.push('{');
                i += 2;
                continue;
            }
            let mut depth = 0;
            let mut j = i + 1;
            let mut quote: Option<char> = None;
            let mut comment = 0;
            while j < cs.len() {
                let d = cs[j];
                if comment > 0 {
                    if d == ':' && cs.get(j + 1) == Some(&')') {
                        comment -= 1;
                        j += 1;
                    } else if d == '(' && cs.get(j + 1) == Some(&':') {
                        comment += 1;
                        j += 1;
                    }
                } else if let Some(q) = quote {
                    if d == q {
                        quote = None;
                    }
                } else if d == '\'' || d == '"' {
                    quote = Some(d);
                } else if d == '(' && cs.get(j + 1) == Some(&':') {
                    comment += 1;
                    j += 1;
                } else if d == '{' {
                    depth += 1;
                } else if d == '}' {
                    if depth == 0 {
                        break;
                    }
                    depth -= 1;
                }
                j += 1;
            }
            if j >= cs.len() {
                return Err(static_err("XTSE0350", format!("an unclosed {{ in {s:?}")));
            }
            if !lit.is_empty() {
                out.push(Raw::Lit(std::mem::take(&mut lit)));
            }
            let e: String = cs[i + 1..j].iter().collect();
            if e.trim().is_empty() {
                // an empty expression, `{}': nothing (XSLT 3.0 allows it)
            } else {
                out.push(Raw::Expr(e));
            }
            i = j + 1;
            continue;
        }
        if c == '}' {
            if cs.get(i + 1) == Some(&'}') {
                lit.push('}');
                i += 2;
                continue;
            }
            return Err(static_err("XTSE0370", format!("a lone }} in {s:?}")));
        }
        lit.push(c);
        i += 1;
    }
    if !lit.is_empty() {
        out.push(Raw::Lit(lit));
    }
    Ok(out)
}

/// An XPath expression's text read by the generated parser in XPath mode
/// and written as the IR the plan compiles, in the static context ST.
pub fn read_xpath(text: &str, st: &Statics) -> CResult<Ir> {
    let sx = match crate::parse::read_here(text, ReadOptions { mode: PegMode::XPath, xml11: false, v40: false, update: false }) {
        Ok((sx, _)) => sx,
        Err(e) if e.code == "unsupported" || e.code == "internal" => return Err(not_yet(format!("the parser: {}", e.message))),
        Err(e) => return Err(static_err(&e.code, format!("{text:?}: {}", e.message))),
    };
    let json = st.ir(&sx).map_err(|u| not_yet(format!("untranslatable {}", u.0)))?;
    Ir::decode(&json).map_err(|e| not_yet(format!("the IR: {e:?}")))
}

/// A stylesheet function's body with its calls in TAIL POSITION made
/// [`crate::xqeval::TailCall`]s (cl plan-0729 H1): an xsl:sequence whose select
/// is one call of a stylesheet function, reached from the body through
/// nothing but xsl:choose branches, xsl:if bodies and local variables (whose
/// scope is the instructions after them), each the only instruction of its
/// sequence constructor — so that the call's value is the body's whole value.
/// The callee then runs in the caller's place, one level of the recursion,
/// as Saxon-HE 13.0 runs it (a black box: a million deep in tail position,
/// SXLM0001 from 3,000 out of it).
fn tail_body(mut body: Vec<Instr>) -> Vec<Instr> {
    if body.len() == 1 {
        let last = body.pop().expect("one instruction");
        body.push(tail_instr(last));
    }
    body
}

fn tail_instr(i: Instr) -> Instr {
    match i {
        Instr::Sequence(Expr::Xq(x)) if matches!(&*x, crate::xqeval::Xq::UserCall(..)) => match Arc::try_unwrap(x) {
            Ok(crate::xqeval::Xq::UserCall(i, args)) => Instr::Sequence(Expr::Ext(Arc::new(crate::xqeval::TailCall { i, args }))),
            Ok(other) => Instr::Sequence(Expr::Xq(Arc::new(other))),
            Err(x) => Instr::Sequence(Expr::Xq(x)),
        },
        // a call in a module of its own base URI: its arguments evaluated
        // under that base, as before
        Instr::Sequence(e) => match tail_based(&e) {
            Some(t) => Instr::Sequence(t),
            None => Instr::Sequence(e),
        },
        Instr::Let { value, ty, body } => Instr::Let { value, ty, body: tail_body(body) },
        Instr::If(test, body) => Instr::If(test, tail_body(body)),
        Instr::Choose(whens, otherwise) => Instr::Choose(whens.into_iter().map(|(t, b)| (t, tail_body(b))).collect(), otherwise.map(tail_body)),
        other => other,
    }
}

/// E, a stylesheet function's call under an xml:base of its own (the
/// compiler's [`super::exec::WithBase`]), as the same base around a
/// [`crate::xqeval::TailCall`]; None for anything else.
fn tail_based(e: &Expr) -> Option<Expr> {
    let Expr::Ext(x) = e else { return None };
    let Some(crate::plan::Part::Base(base, inner)) = x.part() else { return None };
    let call = match inner {
        Expr::Xq(q) => match &**q {
            crate::xqeval::Xq::UserCall(i, args) => Expr::Ext(Arc::new(crate::xqeval::TailCall { i: *i, args: args.clone() })),
            _ => return None,
        },
        other => tail_based(other)?,
    };
    Some(Expr::Ext(Arc::new(super::exec::WithBase { base: base.to_string(), e: call })))
}
