//! The module and prolog actions of actions.lisp ([1] Module, [3]
//! MainModule, [4] LibraryModule, PROLOG-DECLARATIONS and the setters) and
//! the owners they build through (MAIN-MODULE-FORM,
//! MODULE-EXPRESSION-STAMP, DECLARE-FUNCTION …), for XQuery 3.1.

use super::actions::{collapse_ws, err, refuse_annotations, Name, ReadError, Reader, R, XQX_PREDECLARED};
use super::grammar31::p;
use super::peg::Node;
use super::sx::Sx;
use super::write::{FN_URI, XQUERY_PREDECLARED};
use std::rc::Rc;

const SERIALIZATION_NS: &str = "http://www.w3.org/2010/xslt-xquery-serialization";
const XQUERY_NS: &str = "http://www.w3.org/2012/xquery";
const RESERVED_NAMESPACES: &[&str] = &[
    "http://www.w3.org/XML/1998/namespace",
    "http://www.w3.org/2001/XMLSchema",
    "http://www.w3.org/2001/XMLSchema-instance",
    "http://www.w3.org/2005/xpath-functions",
    "http://www.w3.org/2005/xpath-functions/math",
    "http://www.w3.org/2012/xquery",
    "http://www.w3.org/2005/xpath-functions/array",
    "http://www.w3.org/2005/xpath-functions/map",
];

const OUTPUT_DECLARATION_NAMES: &[&str] = &[
    "allow-duplicate-names",
    "byte-order-mark",
    "cdata-section-elements",
    "doctype-public",
    "doctype-system",
    "encoding",
    "escape-uri-attributes",
    "html-version",
    "include-content-type",
    "indent",
    "item-separator",
    "json-node-output-method",
    "media-type",
    "method",
    "normalization-form",
    "omit-xml-declaration",
    "standalone",
    "suppress-indentation",
    "undeclare-prefixes",
    "version",
    "parameter-document",
];

fn kw(k: &'static str) -> Sx {
    Sx::Kw(k)
}

fn form(k: &'static str, args: Vec<Sx>) -> Sx {
    Sx::form(k, args)
}

type N = Rc<Node>;

/// Walk NODE's sub-productions depth first, calling F; F answers whether to
/// descend.
fn walk<'a>(n: &'a Node, f: &mut dyn FnMut(&'a Node) -> bool) {
    for s in n.subs() {
        if f(s) {
            walk(s, f);
        }
    }
}

impl<'s> Reader<'s> {
    pub(super) fn module(&mut self, n: &Node) -> R {
        let mut version = None;
        if let Some(d) = n.child(p::VersionDecl) {
            let lits: Vec<String> = d.children(p::StringLiteral).into_iter().map(|s| self.string_literal_value(&self.text(s).trim_matches(super::notes::is_xml_space).to_string())).collect::<Result<_, _>>()?;
            let (v, e) = if self.tokens_of(d).iter().any(|t| t == "version") { (lits.first().cloned(), lits.get(1).cloned()) } else { (None, lits.first().cloned()) };
            if let Some(v) = &v {
                if !supported_version(v) {
                    return err("XQST0031", format!("XQuery version {v:?} is not supported"));
                }
            }
            if let Some(e) = &e {
                if !encoding_name(e) {
                    return err("XQST0087", format!("{e:?} is not an encoding name"));
                }
            }
            version = v;
        }
        match n.child(p::MainModule) {
            Some(m) => {
                let ir = self.transform(m)?;
                Ok(if version.as_deref() == Some("4.0") { form("language-version", vec![kw("4.0"), ir]) } else { ir })
            }
            None => self.transform(n.child(p::LibraryModule).unwrap()),
        }
    }

    pub fn tokens_of(&self, n: &Node) -> Vec<String> {
        n.kids
            .iter()
            .filter_map(|k| match k {
                super::peg::Kid::T(s, e) => Some(self.src[*s..*e].iter().collect()),
                _ => None,
            })
            .collect()
    }

    fn uri_literal(&self, n: &Node) -> Result<String, ReadError> {
        let t = self.text(n);
        Ok(collapse_ws(&self.string_literal_value(t.trim_matches(super::notes::is_xml_space))?))
    }

    /// PROLOG-NAMESPACE-BINDINGS.
    pub fn prolog_namespace_bindings(&self, prolog: Option<&N>) -> Result<Vec<(String, String)>, ReadError> {
        let mut out = Vec::new();
        let mut failure = None;
        if let Some(pr) = prolog {
            walk(pr, &mut |n| {
                if n.prod == p::NamespaceDecl || n.prod == p::ModuleImport {
                    if let (Some(px), Some(u)) = (n.child(p::NCName), n.child(p::URILiteral)) {
                        match self.uri_literal(u) {
                            Ok(u) => out.push((self.text(px).trim().to_string(), u)),
                            Err(e) => failure = Some(e),
                        }
                    }
                    false
                } else if n.prod == p::SchemaImport {
                    if let (Some(sp), Some(u)) = (n.child(p::SchemaPrefix), n.child(p::URILiteral)) {
                        if let Some(nc) = sp.child(p::NCName) {
                            match self.uri_literal(u) {
                                Ok(u) => out.push((self.text(nc).trim().to_string(), u)),
                                Err(e) => failure = Some(e),
                            }
                        }
                    }
                    false
                } else {
                    true
                }
            });
        }
        match failure {
            Some(e) => Err(e),
            None => Ok(out),
        }
    }

    /// PROLOG-SETTER-VALUE.
    fn prolog_setter_value(&self, prolog: Option<&N>, prod: u16, token: Option<&str>) -> Result<Option<String>, ReadError> {
        let mut found: Option<&Node> = None;
        if let Some(pr) = prolog {
            walk(pr, &mut |n| {
                if found.is_some() {
                    return false;
                }
                if n.prod == prod && token.is_none_or(|t| self.tokens_of(n).iter().any(|x| x == t)) {
                    found = Some(n);
                    return false;
                }
                true
            });
        }
        match found {
            Some(n) => Ok(Some(self.uri_literal(n.child(p::URILiteral).unwrap())?)),
            None => Ok(None),
        }
    }

    fn prolog_default_function_namespace(&self, prolog: Option<&N>) -> Result<Option<String>, ReadError> {
        let mut decls = Vec::new();
        if let Some(pr) = prolog {
            walk(pr, &mut |n| {
                if n.prod == p::DefaultNamespaceDecl {
                    decls.push(n);
                    false
                } else {
                    true
                }
            });
        }
        for d in decls {
            let u = self.uri_literal(d.child(p::URILiteral).unwrap())?;
            if u == "http://www.w3.org/XML/1998/namespace" || u == "http://www.w3.org/2000/xmlns/" {
                return err("XQST0070", format!("{u} cannot be a default namespace"));
            }
        }
        self.prolog_setter_value(prolog, p::DefaultNamespaceDecl, Some("function"))
    }

    fn boundary_preserve_of(&self, prolog: Option<&N>) -> bool {
        let mut found = false;
        if let Some(pr) = prolog {
            walk(pr, &mut |n| {
                if n.prod == p::BoundarySpaceDecl {
                    if self.tokens_of(n).iter().any(|t| t == "preserve") {
                        found = true;
                    }
                    false
                } else {
                    true
                }
            });
        }
        found
    }

    pub(super) fn main_module(&mut self, n: &Node) -> R {
        let prolog = n.child(p::Prolog).cloned();
        let saved = (self.boundary_preserve, self.ns.clone(), self.default_fn_ns.clone());
        self.boundary_preserve = self.boundary_preserve_of(prolog.as_ref());
        let r = (|| {
            self.ns = self.prolog_namespace_bindings(prolog.as_ref())?;
            self.default_fn_ns = self.prolog_default_function_namespace(prolog.as_ref())?;
            let (decls, settings) = self.prolog_declarations(prolog.as_ref(), false)?;
            let body = self.transform(n.child(p::QueryBody).unwrap())?;
            self.check_module_declarations(&decls, None)?;
            Ok(main_module_form(settings, decls, body))
        })();
        (self.boundary_preserve, self.ns, self.default_fn_ns) = saved;
        r
    }

    pub(super) fn library_module(&mut self, n: &Node) -> R {
        let decl = n.child(p::ModuleDecl).unwrap();
        let prefix = self.text(decl.child(p::NCName).unwrap()).trim().to_string();
        let uri = self.uri_literal(decl.child(p::URILiteral).unwrap())?;
        let prolog = n.child(p::Prolog).cloned();
        let saved = (self.boundary_preserve, self.ns.clone(), self.default_fn_ns.clone());
        self.boundary_preserve = self.boundary_preserve_of(prolog.as_ref());
        let r = (|| {
            let mut ns = vec![(prefix.clone(), uri.clone())];
            ns.extend(self.prolog_namespace_bindings(prolog.as_ref())?);
            self.ns = ns;
            self.default_fn_ns = self.prolog_default_function_namespace(prolog.as_ref())?;
            if uri.is_empty() {
                return err("XQST0088", "a module declaration's target namespace is the zero-length string");
            }
            let (decls, settings) = self.prolog_declarations(prolog.as_ref(), true)?;
            self.check_module_declarations(&decls, Some(&uri))?;
            let stamped = stamp_declarations(&settings, decls);
            Ok(form("module", vec![kw("prefix"), Sx::Str(prefix.clone()), kw("uri"), Sx::Str(uri.clone()), kw("prolog"), Sx::list(stamped)]))
        })();
        (self.boundary_preserve, self.ns, self.default_fn_ns) = saved;
        r
    }

    /// PROLOG-DECLARATIONS: (DECLS, SETTINGS).
    fn prolog_declarations(&mut self, prolog: Option<&N>, library: bool) -> Result<(Vec<Sx>, Vec<(&'static str, Sx)>), ReadError> {
        let Some(prolog) = prolog else { return Ok((Vec::new(), Vec::new())) };
        let base_uri = self.prolog_setter_value(Some(prolog), p::BaseURIDecl, None)?;
        let function_ns = self.default_fn_ns.clone();
        self.refuse_repeated_declarations(prolog)?;
        self.refuse_schema_import_conflicts(prolog)?;
        let mut out = Vec::new();
        let mut setters: Vec<Sx> = Vec::new();
        let mut options: Vec<(String, String, String)> = Vec::new();
        self.walk_prolog(prolog, &mut out, &mut setters, &mut options, base_uri.as_deref(), function_ns.as_deref())?;
        let mut settings = prolog_settings_plist(&setters, base_uri)?;
        let default_element = settings.iter().find(|(k, _)| *k == "default-element-namespace").and_then(|(_, v)| if let Sx::Str(s) = v { Some(s.clone()) } else { None });
        let params = self.output_declarations(&options, library, default_element.as_deref())?;
        if !params.is_empty() {
            settings.push(("serialization-parameters", Sx::List(params)));
        }
        Ok((out, settings))
    }

    fn walk_prolog(&mut self, n: &Node, out: &mut Vec<Sx>, setters: &mut Vec<Sx>, options: &mut Vec<(String, String, String)>, base_uri: Option<&str>, fns: Option<&str>) -> Result<(), ReadError> {
        for s in n.subs() {
            let pr = s.prod;
            if pr == p::FunctionDecl {
                out.push(self.function_declaration(s, fns)?);
            } else if pr == p::VarDecl {
                out.push(self.variable_declaration(s)?);
            } else if pr == p::ContextItemDecl {
                out.push(self.context_item_decl(s)?);
            } else if pr == p::RevalidationDecl {
                // cl plan-0573 (decision 959): XQUF 3.0 §4.1 as the CL reader
                // keeps it (READ-REVALIDATION-DECLARATION), the setter
                // (:revalidation MODE) the module's expressions are stamped
                // with; XUST0003 for a second (refuse_repeated_declarations).
                // XUST0026 (XQUF 3.0 §3.1) is not raised: the CL engine
                // supports all three modes, and a strict or lax list is owed
                // to it (cl plan-0522)
                let tokens = self.tokens_of(s);
                let mode = ["skip", "strict", "lax"].into_iter().find(|m| tokens.iter().any(|t| t == m)).unwrap_or("skip");
                setters.push(form("revalidation", vec![kw(mode)]));
            } else if pr == p::AnnotatedDecl {
                let before = out.len();
                let kind = if s.child(p::VarDecl).is_some() { "variable" } else { "function" };
                let mut anns = Vec::new();
                let mut names = Vec::new();
                // cl plan-0573: the bare keyword `updating' (XQUF 3.0 §2.3.1)
                // `behaves exactly as if the %updating annotation was
                // specified instead' — its IR the annotation's
                // (COMPATIBILITY-ANNOTATION-IR), in the declaration's order
                for a in s.subs().filter(|a| a.prod == p::Annotation || a.prod == p::CompatibilityAnnotation) {
                    if a.prod == p::CompatibilityAnnotation {
                        names.push((XQUERY_NS.to_string(), "updating".to_string()));
                        anns.push(Sx::List(vec![Sx::pair(Sx::str(XQUERY_NS), Sx::str("updating"))]));
                        continue;
                    }
                    let ir = self.annotation_ir_pub(a)?;
                    if let Some(Sx::Pair(u, l)) = ir.items().first() {
                        if let (Sx::Str(u), Sx::Str(l)) = (&**u, &**l) {
                            names.push((u.clone(), l.clone()));
                        }
                    }
                    anns.push(ir);
                }
                self.walk_prolog(s, out, setters, options, base_uri, fns)?;
                refuse_annotations(kind, &names)?;
                let private = names.iter().any(|(u, l)| u == XQUERY_NS && l == "private");
                for d in out[before..].iter_mut() {
                    if let Sx::List(v) = d {
                        if !anns.is_empty() {
                            v.push(kw("annotations"));
                            v.push(Sx::List(anns.clone()));
                        }
                        if private {
                            v.push(kw("private"));
                            v.push(Sx::T);
                        }
                    }
                }
            } else if pr == p::ModuleImport {
                let uris = s.children(p::URILiteral).into_iter().map(|u| self.uri_literal(u)).collect::<Result<Vec<_>, _>>()?;
                let prefix = s.child(p::NCName).map(|x| Sx::Str(self.text(x).trim().to_string())).unwrap_or(Sx::Nil);
                out.push(form("import-module", vec![prefix, Sx::Str(uris[0].clone()), Sx::list(uris[1..].iter().map(|u| Sx::Str(u.clone())).collect())]));
            } else if [p::DefaultCollationDecl, p::EmptyOrderDecl, p::SchemaImport, p::DefaultNamespaceDecl, p::ConstructionDecl, p::DecimalFormatDecl, p::CopyNamespacesDecl].contains(&pr) {
                if let Some(x) = self.prolog_setter(s, base_uri)? {
                    setters.push(x);
                }
            } else if pr == p::BoundarySpaceDecl {
            } else if pr == p::OptionDecl {
                options.push(self.option_declaration(s)?);
            } else {
                self.walk_prolog(s, out, setters, options, base_uri, fns)?;
            }
        }
        Ok(())
    }

    fn annotation_ir_pub(&mut self, a: &Node) -> R {
        let name = match self.eqname_parts(a.child(p::EQName).unwrap())? {
            Name::Local(l) => (XQUERY_NS.to_string(), l),
            Name::Uri(u, l) => (collapse_ws(&u), l),
            Name::Prefix(q, l) => {
                let uri = self
                    .ns
                    .iter()
                    .find(|(k, _)| *k == q)
                    .map(|(_, u)| u.clone())
                    .or_else(|| super::write::IMPLICIT_NAMESPACES.iter().find(|(k, _)| *k == q).map(|(_, u)| u.to_string()))
                    .or_else(|| XQUERY_PREDECLARED.iter().find(|(k, _)| *k == q).map(|(_, u)| u.to_string()));
                (uri.unwrap_or_default(), l)
            }
        };
        let mut v = vec![Sx::pair(Sx::Str(name.0), Sx::Str(name.1))];
        v.extend(self.annotation_values(a)?);
        Ok(Sx::List(v))
    }

    fn refuse_repeated_declarations(&self, prolog: &Node) -> Result<(), ReadError> {
        let mut kinds: Vec<&'static str> = Vec::new();
        walk(prolog, &mut |n| {
            let k = match n.prod {
                x if x == p::DefaultNamespaceDecl => Some(if self.tokens_of(n).iter().any(|t| t == "element") { "default-element-namespace" } else { "default-function-namespace" }),
                x if x == p::ConstructionDecl => Some("construction"),
                x if x == p::ContextItemDecl => Some("context-item"),
                x if x == p::DefaultCollationDecl => Some("default-collation"),
                x if x == p::BaseURIDecl => Some("base-uri"),
                x if x == p::CopyNamespacesDecl => Some("copy-namespaces"),
                x if x == p::OrderingModeDecl => Some("ordering-mode"),
                x if x == p::EmptyOrderDecl => Some("empty-order"),
                x if x == p::BoundarySpaceDecl => Some("boundary-space"),
                // cl plan-0490: XQUF 3.0 §4.1, asked before the mode is
                // (src/xquery-update/actions.lisp READ-REVALIDATION-DECLARATION)
                x if x == p::RevalidationDecl => Some("revalidation"),
                _ => None,
            };
            match k {
                Some(k) => {
                    kinds.push(k);
                    false
                }
                None => true,
            }
        });
        let mut seen = Vec::new();
        for k in kinds {
            if seen.contains(&k) {
                let code = match k {
                    "construction" => "XQST0067",
                    "context-item" => "XQST0099",
                    "default-collation" => "XQST0038",
                    "base-uri" => "XQST0032",
                    "default-element-namespace" | "default-function-namespace" => "XQST0066",
                    "copy-namespaces" => "XQST0055",
                    "ordering-mode" => "XQST0065",
                    "empty-order" => "XQST0069",
                    "revalidation" => "XUST0003",
                    _ => "XQST0068",
                };
                return err(code, format!("more than one {k} declaration"));
            }
            seen.push(k);
        }
        Ok(())
    }

    /// REFUSE-SCHEMA-IMPORT-CONFLICTS: XQST0057, XQST0058.
    fn refuse_schema_import_conflicts(&self, prolog: &Node) -> Result<(), ReadError> {
        let mut imports = Vec::new();
        walk(prolog, &mut |n| {
            if n.prod == p::SchemaImport {
                imports.push(n);
                false
            } else {
                true
            }
        });
        let mut seen: Vec<String> = Vec::new();
        for n in imports {
            let ns = self.uri_literal(n.child(p::URILiteral).unwrap())?;
            let bound = n.child(p::SchemaPrefix).is_some_and(|sp| sp.child(p::NCName).is_some());
            if bound && ns.is_empty() {
                return err("XQST0057", "a schema import of no target namespace binds a prefix");
            }
            if seen.contains(&ns) {
                return err("XQST0058", format!("the target namespace {ns:?} is imported twice"));
            }
            seen.push(ns);
        }
        Ok(())
    }

    fn function_declaration(&mut self, f: &Node, default_ns: Option<&str>) -> R {
        let name = f.child(p::EQName).unwrap();
        let mut namespaces: Vec<(String, String)> = self.ns.clone();
        namespaces.extend(XQX_PREDECLARED.iter().map(|(a, b)| (a.to_string(), b.to_string())));
        namespaces.extend(XQUERY_PREDECLARED.iter().map(|(a, b)| (a.to_string(), b.to_string())));
        let parts = self.eqname_parts(name)?;
        let (local, namespace) = match &parts {
            Name::Uri(u, l) => (l.clone(), Some(u.clone())),
            Name::Prefix(q, l) if !q.is_empty() => (l.clone(), namespaces.iter().find(|(k, _)| k == q).map(|(_, u)| u.clone())),
            Name::Prefix(_, l) | Name::Local(l) => (l.clone(), Some(default_ns.unwrap_or(FN_URI).to_string())),
        };
        match namespace.as_deref() {
            Some("") => return err("XQST0060", format!("the declared function {local} is in no namespace")),
            Some(u) if RESERVED_NAMESPACES.contains(&u) => return err("XQST0045", format!("function {local} is declared in the reserved namespace {u}")),
            _ => {}
        }
        let qname = match parts {
            Name::Uri(u, l) => Sx::List(vec![form("uri", vec![Sx::Str(u)]), Sx::Str(l)]),
            Name::Prefix(q, l) if !q.is_empty() => Sx::List(vec![Sx::Str(q), Sx::Str(l)]),
            Name::Prefix(_, l) | Name::Local(l) => match default_ns {
                Some(d) if d != FN_URI => Sx::List(vec![form("uri", vec![Sx::str(d)]), Sx::Str(l)]),
                _ => Sx::Str(l),
            },
        };
        let mut params = Vec::new();
        let mut seen: Vec<Sx> = Vec::new();
        if let Some(pl) = f.child(p::ParamList) {
            for prm in pl.subs() {
                let nm = self.var_symbol(prm.child(p::EQName).unwrap())?;
                if seen.contains(&nm) {
                    return err("XQST0039", "two parameters of a function declaration have one name");
                }
                seen.push(nm.clone());
                params.push(match prm.child(p::TypeDeclaration) {
                    Some(td) => Sx::List(vec![nm, kw("type"), self.transform(td)?]),
                    None => nm,
                });
            }
        }
        // under 4.0 the draft's ParamListWithDefaults (FUNCTION-DECLARATION-
        // PARAMETERS): (NAME [:type T] [:default D])
        if let Some(pl) = f.child(super::grammar40::p::ParamListWithDefaults) {
            for prm in pl.subs() {
                let nt = prm.child(super::grammar40::p::VarNameAndType).unwrap();
                let nm = self.var_symbol(nt.child(p::EQName).unwrap())?;
                if seen.contains(&nm) {
                    return err("XQST0039", "two parameters of a function declaration have one name");
                }
                seen.push(nm.clone());
                let mut v = vec![nm.clone()];
                if let Some(td) = nt.child(p::TypeDeclaration) {
                    v.push(kw("type"));
                    v.push(self.transform(td)?);
                }
                if let Some(d) = prm.child(p::ExprSingle) {
                    v.push(kw("default"));
                    v.push(self.transform(d)?);
                }
                params.push(if v.len() == 1 { nm } else { Sx::List(v) });
            }
        }
        let rt = match f.child(p::SequenceType) {
            Some(s) => Some(self.transform(s)?),
            None => None,
        };
        let mut v = vec![kw("function"), qname, kw("params"), Sx::list(params)];
        if let Some(rt) = rt {
            v.push(kw("return-type"));
            v.push(rt);
        }
        match f.child(p::FunctionBody) {
            Some(b) => {
                v.push(kw("body"));
                v.push(self.transform(b.child(p::EnclosedExpr).unwrap())?);
            }
            None => {
                v.push(kw("external"));
                v.push(Sx::T);
            }
        }
        Ok(Sx::List(v))
    }

    fn variable_declaration(&mut self, v: &Node) -> R {
        let name = self.var_symbol(v.child(p::VarName).unwrap())?;
        let ty = match v.child(p::TypeDeclaration) {
            Some(t) => Some(self.transform(t)?),
            None => None,
        };
        let mut out = match v.child(p::VarValue) {
            Some(val) => vec![kw("variable"), name, kw("="), self.transform(val.subs().next().unwrap())?],
            None => {
                let d = match v.child(p::VarDefaultValue) {
                    Some(d) => self.transform(d.subs().next().unwrap())?,
                    None => Sx::Nil,
                };
                vec![kw("variable"), name, kw("external"), d]
            }
        };
        if let Some(t) = ty {
            out.push(kw("type"));
            out.push(t);
        }
        Ok(Sx::List(out))
    }

    fn context_item_decl(&mut self, n: &Node) -> R {
        let mut v = vec![kw("context-item-decl")];
        // under 4.0 also the draft's ContextValueDecl, `declare context
        // value [as SequenceType]' (CONTEXT-ITEM-DECLARATION's :context-value)
        if let Some(st) = n.child(p::SequenceType) {
            v.push(kw("type"));
            v.push(self.transform(st)?);
        } else if let Some(t) = n.child(p::ItemType) {
            v.push(kw("type"));
            v.push(form("seq-type", vec![self.transform(t)?]));
        }
        if let Some(val) = n.child(p::VarValue).or_else(|| n.child(p::VarDefaultValue)) {
            v.push(kw("value"));
            v.push(self.transform(val.subs().next().unwrap())?);
        }
        if self.tokens_of(n).iter().any(|t| t == "external") {
            v.push(kw("external"));
            v.push(Sx::T);
        }
        if self.tokens_of(n).iter().any(|t| t == "value") {
            v.push(kw("context-value"));
            v.push(Sx::T);
        }
        Ok(Sx::List(v))
    }

    fn prolog_setter(&mut self, n: &Node, base_uri: Option<&str>) -> Result<Option<Sx>, ReadError> {
        let pr = n.prod;
        let toks = self.tokens_of(n);
        Ok(Some(if pr == p::DefaultCollationDecl {
            let u = self.uri_literal(n.child(p::URILiteral).unwrap())?;
            form("default-collation", vec![Sx::Str(resolve_collation(&u, base_uri)?)])
        } else if pr == p::DecimalFormatDecl {
            form("decimal-format", vec![self.decimal_format_entry(n)?])
        } else if pr == p::CopyNamespacesDecl {
            let pm = self.tokens_of(n.child(p::PreserveMode).unwrap()).into_iter().next().unwrap_or_default();
            let im = self.tokens_of(n.child(p::InheritMode).unwrap()).into_iter().next().unwrap_or_default();
            form("copy-namespaces", vec![Sx::List(vec![kw(if pm == "preserve" { "preserve" } else { "no-preserve" }), kw(if im == "inherit" { "inherit" } else { "no-inherit" })])])
        } else if pr == p::EmptyOrderDecl {
            form("default-order-empty", vec![kw(if toks.iter().any(|t| t == "greatest") { "greatest" } else { "least" })])
        } else if pr == p::SchemaImport {
            let uris = n.children(p::URILiteral).into_iter().map(|u| self.uri_literal(u)).collect::<Result<Vec<_>, _>>()?;
            let default = n.child(p::SchemaPrefix).is_some_and(|sp| self.tokens_of(sp).iter().any(|t| t == "default"));
            let mut v = vec![Sx::Str(uris[0].clone()), Sx::list(uris[1..].iter().map(|u| Sx::Str(u.clone())).collect()), if default { Sx::T } else { Sx::Nil }];
            // the draft's `fixed' (SCHEMA-IMPORT-DECLARATION's FIXED-P)
            if n.child(p::SchemaPrefix).is_some_and(|sp| self.tokens_of(sp).iter().any(|t| t == "fixed")) {
                v.push(Sx::T);
            }
            form("import-schema", v)
        } else if pr == p::DefaultNamespaceDecl {
            if !toks.iter().any(|t| t == "element") {
                return Ok(None);
            }
            // the draft's `fixed' (spec:xquery-40#id-default-namespace)
            let fixed = if toks.iter().any(|t| t == "fixed") { Sx::T } else { Sx::Nil };
            form("default-element-namespace", vec![Sx::Str(self.uri_literal(n.child(p::URILiteral).unwrap())?), fixed])
        } else if pr == p::ConstructionDecl {
            form("construction-mode", vec![kw(if toks.iter().any(|t| t == "strip") { "strip" } else { "preserve" })])
        } else {
            return Ok(None);
        }))
    }

    fn decimal_format_entry(&mut self, n: &Node) -> R {
        let key = match n.child(p::EQName) {
            None => Sx::Nil,
            Some(e) => Sx::Str(match self.eqname_parts(e)? {
                Name::Local(l) => format!("Q{{}}{l}"),
                Name::Uri(u, l) => format!("Q{{{u}}}{l}"),
                Name::Prefix(q, l) => {
                    let u = self.ns.iter().find(|(k, _)| *k == q).map(|(_, u)| u.clone()).or_else(|| XQX_PREDECLARED.iter().find(|(k, _)| *k == q).map(|(_, u)| u.to_string()));
                    match u {
                        Some(u) => format!("Q{{{u}}}{l}"),
                        None => return err("XPST0081", format!("the prefix {q} of a decimal format name is not bound")),
                    }
                }
            }),
        };
        let names = n.children(p::DFPropertyName);
        let values = n.children(p::StringLiteral);
        let mut props: Vec<(String, String)> = Vec::new();
        for (pn, v) in names.into_iter().zip(values) {
            let name = self.text(pn).trim().to_string();
            if props.iter().any(|(k, _)| *k == name) {
                return err("XQST0114", format!("a decimal format declaration defines {name} more than once"));
            }
            props.push((name, self.string_literal_value(self.text(v).trim_matches(super::notes::is_xml_space))?));
        }
        for (name, value) in &props {
            if !(name == "infinity" || name == "NaN" || value.chars().count() == 1) {
                return err("XQST0097", format!("{value:?} is not a valid value for the decimal format property {name}"));
            }
            if name == "zero-digit" && !ZERO_DIGITS.contains(&(value.chars().next().unwrap() as u32)) {
                return err("XQST0097", format!("decimal format zero-digit {value:?} is not a digit whose value is zero"));
            }
        }
        if let Some(c) = picture_clash(&props) {
            return err("XQST0098", format!("decimal format uses {c:?} for two picture-string characters"));
        }
        let mut v = vec![key];
        v.extend(props.into_iter().map(|(a, b)| Sx::pair(Sx::Str(a), Sx::Str(b))));
        Ok(Sx::List(v))
    }

    fn option_declaration(&mut self, n: &Node) -> Result<(String, String, String), ReadError> {
        let (uri, local) = match self.eqname_parts(n.child(p::EQName).unwrap())? {
            Name::Uri(u, l) => (u, l),
            Name::Local(l) => (XQUERY_NS.to_string(), l),
            Name::Prefix(q, l) => {
                let u = self.ns.iter().find(|(k, _)| *k == q).map(|(_, u)| u.clone()).or_else(|| XQX_PREDECLARED.iter().find(|(k, _)| *k == q).map(|(_, u)| u.to_string()));
                match u {
                    Some(u) => (u, l),
                    None => return err("XPST0081", format!("the prefix {q} of an option is not bound")),
                }
            }
        };
        let v = self.string_literal_value(self.text(n.child(p::StringLiteral).unwrap()).trim_matches(super::notes::is_xml_space))?;
        Ok((uri, local, v))
    }

    fn output_declarations(&self, options: &[(String, String, String)], library: bool, default_element: Option<&str>) -> Result<Vec<Sx>, ReadError> {
        let mut out: Vec<(String, String)> = Vec::new();
        for (uri, local, value) in options {
            if uri != SERIALIZATION_NS {
                continue;
            }
            if library {
                return err("XQST0108", format!("an output declaration ({local}) in a library module"));
            }
            if !OUTPUT_DECLARATION_NAMES.contains(&local.as_str()) {
                return err("XQST0109", format!("{local} is not a serialization parameter an output declaration may name"));
            }
            if out.iter().any(|(k, _)| k == local) {
                return err("XQST0110", format!("the serialization parameter {local} is declared more than once"));
            }
            let v = if local == "cdata-section-elements" || local == "suppress-indentation" {
                let mut names = Vec::new();
                for nm in value.split(super::notes::is_xml_space).filter(|s| !s.is_empty()) {
                    names.push(match nm.find(':') {
                        _ if nm.len() > 1 && nm.starts_with("Q{") => nm.to_string(),
                        Some(0) => format!("Q{{{XQUERY_NS}}}{}", &nm[1..]),
                        Some(c) => {
                            let q = &nm[..c];
                            let u = self.ns.iter().find(|(k, _)| k == q).map(|(_, u)| u.clone()).or_else(|| XQX_PREDECLARED.iter().find(|(k, _)| *k == q).map(|(_, u)| u.to_string()));
                            match u {
                                Some(u) => format!("Q{{{u}}}{}", &nm[c + 1..]),
                                None => return err("XPST0081", format!("the prefix {q} is not bound")),
                            }
                        }
                        None => format!("Q{{{}}}{nm}", default_element.unwrap_or("")),
                    });
                }
                names.join(" ")
            } else {
                value.clone()
            };
            out.push((local.clone(), v));
        }
        Ok(out.into_iter().map(|(a, b)| Sx::pair(Sx::Str(a), Sx::Str(b))).collect())
    }

    /// The static checks of MODULE-DECLARATIONS this port makes.
    fn check_module_declarations(&self, decls: &[Sx], target: Option<&str>) -> Result<(), ReadError> {
        // XQST0070: a reserved prefix or namespace bound (REQUIRE-UNRESERVED-NAMESPACE-BINDINGS)
        for (prefix, uri) in &self.ns {
            if prefix == "xml" || prefix == "xmlns" || uri == "http://www.w3.org/XML/1998/namespace" || uri == "http://www.w3.org/2000/xmlns/" {
                return err("XQST0070", format!("the prolog binds the prefix {prefix} to {uri:?}, a reserved prefix or namespace"));
            }
        }
        // XQST0033: a prefix bound twice (REQUIRE-DISTINCT-NAMESPACE-PREFIXES); a
        // library's own prefix once more when it imports its own namespace
        let mut bindings = self.ns.clone();
        if let Some(t) = target {
            let own = bindings[0].clone();
            if decls.iter().any(|d| d.is_form("import-module") && d.items()[1] == Sx::Str(own.0.clone()) && d.items()[2] == Sx::str(t)) {
                bindings.remove(0);
            }
        }
        for (i, (prefix, _)) in bindings.iter().enumerate() {
            if bindings[i + 1..].iter().any(|(q, _)| q == prefix) {
                return err("XQST0033", format!("the prolog binds the prefix {prefix} more than once"));
            }
        }
        // XQST0047, XQST0088: module imports
        let mut imports: Vec<String> = Vec::new();
        for d in decls {
            if d.is_form("import-module") {
                if let Sx::Str(u) = &d.items()[2] {
                    if u.is_empty() {
                        return err("XQST0088", "a module import's target namespace is the zero-length string");
                    }
                    if imports.contains(u) {
                        return err("XQST0047", format!("two module imports of {u}"));
                    }
                    imports.push(u.clone());
                }
            }
        }
        // XQST0049: two variables of one name
        let mut vars: Vec<String> = Vec::new();
        let st = super::write::Statics { namespaces: self.ns.clone(), default_element_namespace: String::new() };
        for d in decls {
            if d.is_form("variable") {
                let n = st.variable_name(&d.items()[1]).unwrap_or_default();
                if vars.contains(&n) {
                    return err("XQST0049", format!("two variables named {n}"));
                }
                vars.push(n);
            }
        }
        if let Some(t) = target {
            // XQST0048: a library's variables in its target namespace
            for d in decls {
                if d.is_form("variable") {
                    let n = st.variable_name(&d.items()[1]).unwrap_or_default();
                    if !n.starts_with(&format!("Q{{{t}}}")) {
                        return err("XQST0048", format!("variable {n} is not in the library's target namespace"));
                    }
                }
            }
            // XQST0113: a library's context item declaration has no value
            for d in decls {
                if d.is_form("context-item-decl") && d.getf(1, "value").is_some() {
                    return err("XQST0113", "a library module's context item declaration has a value");
                }
            }
        }
        // XQST0034: two functions of one expanded name and arity
        let mut keys: Vec<(String, usize)> = Vec::new();
        for d in decls {
            if d.is_form("function") {
                let name = &d.items()[1];
                let uri_local = match name {
                    Sx::Str(l) => (self.default_fn_ns.clone().unwrap_or(FN_URI.into()), l.clone()),
                    Sx::List(v) => {
                        let local = if let Sx::Str(l) = &v[1] { l.clone() } else { String::new() };
                        let uri = match &v[0] {
                            Sx::Str(q) => self.ns.iter().find(|(k, _)| k == q).map(|(_, u)| u.clone()).or_else(|| XQX_PREDECLARED.iter().find(|(k, _)| k == q).map(|(_, u)| u.to_string())).unwrap_or_else(|| format!("prefix:{q}")),
                            other => match other.items().get(1) {
                                Some(Sx::Str(u)) => u.clone(),
                                _ => String::new(),
                            },
                        };
                        (uri, local)
                    }
                    _ => continue,
                };
                if let Some(t) = target {
                    if uri_local.0 != t {
                        return err("XQST0048", format!("function {} is not in the library's target namespace", uri_local.1));
                    }
                }
                let arity = d.getf(2, "params").map(|p| p.items().len()).unwrap_or(0);
                let k = (format!("Q{{{}}}{}", uri_local.0, uri_local.1), arity);
                if keys.contains(&k) {
                    return err("XQST0034", format!("two functions {}#{}", k.0, k.1));
                }
                keys.push(k);
            }
        }
        Ok(())
    }
}

fn supported_version(v: &str) -> bool {
    if v == "4.0" {
        return true;
    }
    let Some((a, b)) = v.split_once('.') else { return false };
    let num = |s: &str| (!s.is_empty() && s.chars().all(|c| c.is_ascii_digit())).then(|| s.parse::<u64>().ok()).flatten();
    match (num(a), num(b)) {
        (Some(1), Some(0)) => true,
        (Some(3), Some(m)) => m <= 1,
        _ => false,
    }
}

fn encoding_name(e: &str) -> bool {
    let mut cs = e.chars();
    matches!(cs.next(), Some(c) if c.is_ascii_alphabetic()) && cs.all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

/// DEFAULT-COLLATION-URI: the URI resolved against the prolog's base URI,
/// refused (XQST0038) unless a collation this processor provides.
fn resolve_collation(uri: &str, base: Option<&str>) -> Result<String, ReadError> {
    let resolved = if uri.contains(':') {
        uri.to_string()
    } else {
        match base {
            Some(b) => match b.rfind('/') {
                Some(i) => format!("{}{}", &b[..=i], uri),
                None => uri.to_string(),
            },
            None => uri.to_string(),
        }
    };
    let known = resolved == "http://www.w3.org/2005/xpath-functions/collation/codepoint"
        || resolved == "http://www.w3.org/2005/xpath-functions/collation/html-ascii-case-insensitive"
        || resolved == "http://www.w3.org/2010/09/qt-fots-catalog/collation/caseblind"
        || resolved.starts_with("http://www.w3.org/2013/collation/UCA");
    if known {
        Ok(resolved)
    } else {
        err("XQST0038", format!("default collation {uri:?} is not among the statically known collations"))
    }
}

/// PROLOG-SETTINGS-PLIST: the setters in their fixed order.
fn prolog_settings_plist(setters: &[Sx], base_uri: Option<String>) -> Result<Vec<(&'static str, Sx)>, ReadError> {
    let value = |k: &str| setters.iter().find(|s| s.is_form(k)).map(|s| s.items()[1].clone()).unwrap_or(Sx::Nil);
    let schemas: Vec<Sx> = setters
        .iter()
        .filter(|s| s.is_form("import-schema"))
        .map(|s| {
            let mut v = vec![s.items()[1].clone()];
            v.extend(s.items()[2].items().iter().cloned());
            Sx::List(v)
        })
        .collect();
    let mut den = Sx::Nil;
    let mut fixed = Sx::Nil;
    for s in setters {
        if s.is_form("default-element-namespace") {
            den = s.items()[1].clone();
            fixed = s.items()[2].clone();
            break;
        }
        if s.is_form("import-schema") && !s.items()[3].is_nil() {
            den = s.items()[1].clone();
            break;
        }
    }
    let dfs: Vec<Sx> = setters.iter().filter(|s| s.is_form("decimal-format")).map(|s| s.items()[1].clone()).collect();
    for (i, d) in dfs.iter().enumerate() {
        if dfs[i + 1..].iter().any(|e| e.items().first() == d.items().first()) {
            return err("XQST0111", "two decimal formats of one name in one prolog");
        }
    }
    Ok(vec![
        ("construction-mode", value("construction-mode")),
        ("import-schemas", Sx::list(schemas)),
        ("static-base-uri", base_uri.map(Sx::Str).unwrap_or(Sx::Nil)),
        ("default-collation", value("default-collation")),
        ("default-element-namespace", den),
        ("element-namespace-fixed", fixed),
        ("default-order-empty", value("default-order-empty")),
        ("copy-namespaces", value("copy-namespaces")),
        ("decimal-formats", Sx::list(dfs)),
        // cl plan-0573: the facility's setter, after the core's (XQUF 3.0
        // §4.1; CL's register-module-default-setting order)
        ("revalidation", value("revalidation")),
    ])
}

const STAMP_ORDER: &[&str] = &[
    "serialization-parameters",
    "construction-mode",
    "import-schemas",
    "static-base-uri",
    "default-collation",
    "default-order-empty",
    "element-namespace-fixed",
    "default-element-namespace",
    "decimal-formats",
    "copy-namespaces",
    // cl plan-0573: XQUF 3.0 §4.1's, innermost
    "revalidation",
];

/// MODULE-EXPRESSION-STAMP.
fn stamp(settings: &[(&'static str, Sx)], ir: Sx) -> Sx {
    let get = |k: &str| settings.iter().find(|(x, _)| *x == k).map(|(_, v)| v.clone()).unwrap_or(Sx::Nil);
    let mut ir = ir;
    for k in STAMP_ORDER.iter().rev() {
        let v = if *k == "element-namespace-fixed" {
            if !get("default-element-namespace").is_nil() && !get(k).is_nil() {
                Sx::T
            } else {
                Sx::Nil
            }
        } else {
            get(k)
        };
        if !v.is_nil() {
            ir = Sx::form(k, vec![v, ir]);
        }
    }
    ir
}

/// MODULE-DECLARATIONS' stamping of each declaration's expressions.
fn stamp_declarations(settings: &[(&'static str, Sx)], decls: Vec<Sx>) -> Vec<Sx> {
    decls
        .into_iter()
        .map(|d| {
            let Sx::List(mut v) = d else { return d };
            match v.first() {
                Some(Sx::Kw("function")) => {
                    for i in (2..v.len()).step_by(2) {
                        if v[i] == Sx::Kw("body") && i + 1 < v.len() && !v[i + 1].is_nil() {
                            let b = std::mem::replace(&mut v[i + 1], Sx::Nil);
                            v[i + 1] = stamp(settings, b);
                        }
                    }
                }
                Some(Sx::Kw("variable")) if v.len() > 3 => {
                    if !v[3].is_nil() {
                        let e = std::mem::replace(&mut v[3], Sx::Nil);
                        v[3] = stamp(settings, e);
                    }
                }
                Some(Sx::Kw("context-item-decl")) => {
                    for i in (1..v.len()).step_by(2) {
                        if v[i] == Sx::Kw("value") && i + 1 < v.len() && !v[i + 1].is_nil() {
                            let e = std::mem::replace(&mut v[i + 1], Sx::Nil);
                            v[i + 1] = stamp(settings, e);
                        }
                    }
                }
                _ => {}
            }
            Sx::List(v)
        })
        .collect()
}

/// MAIN-MODULE-FORM.
fn main_module_form(settings: Vec<(&'static str, Sx)>, decls: Vec<Sx>, body: Sx) -> Sx {
    let module_wide = ["serialization-parameters", "construction-mode", "import-schemas"];
    let per: Vec<(&'static str, Sx)> = settings.iter().filter(|(k, _)| !module_wide.contains(k)).cloned().collect();
    let decls = stamp_declarations(&per, decls);
    let body = stamp(&per, body);
    let wide: Vec<(&'static str, Sx)> = settings.iter().filter(|(k, _)| module_wide.contains(k)).cloned().collect();
    let inner = if decls.is_empty() { body } else { Sx::form("main-module", vec![Sx::Kw("prolog"), Sx::List(decls), Sx::Kw("body"), body]) };
    stamp(&wide, inner)
}

/// The Unicode decimal digits whose value is zero (Nd), for zero-digit.
const ZERO_DIGITS: &[u32] = &[
    0x30, 0x660, 0x6F0, 0x7C0, 0x966, 0x9E6, 0xA66, 0xAE6, 0xB66, 0xBE6, 0xC66, 0xCE6, 0xD66, 0xDE6, 0xE50, 0xED0, 0xF20, 0x1040, 0x1090, 0x17E0, 0x1810, 0x1946, 0x19D0, 0x1A80, 0x1A90, 0x1B50, 0x1BB0,
    0x1C40, 0x1C50, 0xA620, 0xA8D0, 0xA900, 0xA9D0, 0xA9F0, 0xAA50, 0xABF0, 0xFF10, 0x104A0, 0x10D30, 0x11066, 0x110F0, 0x11136, 0x111D0, 0x112F0, 0x11450, 0x114D0, 0x11650, 0x116C0, 0x11730,
    0x118E0, 0x11950, 0x11C50, 0x11D50, 0x11DA0, 0x16A60, 0x16AC0, 0x16B50, 0x1D7CE, 0x1D7D8, 0x1D7E2, 0x1D7EC, 0x1D7F6, 0x1E140, 0x1E2F0, 0x1E950, 0x1FBF0,
];

/// FN::DECIMAL-FORMAT-PICTURE-CLASH over the declaration's properties and
/// the defaults: a character two picture roles share.
fn picture_clash(props: &[(String, String)]) -> Option<char> {
    let get = |k: &str, d: char| props.iter().find(|(n, _)| n == k).and_then(|(_, v)| v.chars().next()).unwrap_or(d);
    let zero = get("zero-digit", '0') as u32;
    let mut chars = vec![get("decimal-separator", '.'), get("exponent-separator", 'e'), get("grouping-separator", ','), get("percent", '%'), get("per-mille", '\u{2030}'), get("digit", '#'), get("pattern-separator", ';')];
    chars.extend((0..10).filter_map(|i| char::from_u32(zero + i)));
    for (i, c) in chars.iter().enumerate() {
        if chars[i + 1..].contains(c) {
            return Some(*c);
        }
    }
    None
}
