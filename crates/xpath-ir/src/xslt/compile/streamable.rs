//! XSLT 3.0 §19 Streamability at the stylesheet's level (cl plan-0699): what
//! XSLT 3.0 §19.8.3 says of a sequence constructor, XSLT 3.0 §19.8.4 of each
//! instruction, XSLT 3.0 §19.8.7 of a value template, and the guarantee of
//! XSLT 3.0 §19.10 — a construct declared streamable (a template rule of a
//! streamable mode, a stylesheet function's streamability category, an
//! attribute set, an accumulator, an xsl:source-document, an
//! xsl:merge-source) is guaranteed streamable, or the stylesheet is refused,
//! XTSE3430. Ported rule for rule from the CL engine's
//! src/xslt/streamability.lisp; the expressions' half is
//! super::super::streamability.
//!
//! It reads the stylesheet's own elements beside the compiler, which the
//! instructions it has compiled do not keep the expressions of; and nothing
//! is read unless the stylesheet declares something streamable, so any other
//! compiles as it did.

use super::*;
use crate::xslt::streamability::*;
use std::rc::Rc;
use xquery_parser::sx::Sx;
use Posture::*;
use Sweep::*;
use Usage::*;

/// One construct's verdict: [`streamability_report`]'s row.
#[derive(Clone, Debug, PartialEq)]
pub struct Verdicts {
    /// Declared streamable in the stylesheet, or judged as if its mode were.
    pub declared: bool,
    /// The mode of a template rule, or the kind of another declaration.
    pub mode: String,
    /// A template rule's match attribute; none for another declaration.
    pub pattern: Option<String>,
    /// Why it is not guaranteed streamable; none when it is.
    pub refusal: Option<String>,
}

/// The stylesheet's declarations as the analysis asks for them.
pub(super) struct Sheet<'a, 'x> {
    pub decls: &'x [Decl<'a>],
    /// The functions in force: namespace, local name, declaration.
    pub functions: Vec<(String, String, usize)>,
    pub simplified: Option<NodeRef<'a>>,
}

/// What encloses an instruction beside its expressions' context.
#[derive(Clone)]
struct At<'e> {
    cx: Ctx<'e>,
    /// A child of xsl:fork (XSLT 3.0 §19.8.4.19 permits group-by there).
    in_fork: bool,
    /// The enclosing xsl:iterate's parameters and their types.
    iterate: Rc<Vec<(String, Option<Ty>)>>,
    /// The nearest enclosing xsl:for-each-group's select's posture.
    group_posture: Option<Posture>,
    /// In an xsl:accumulator-rule of that phase.
    phase: Option<After>,
    /// In what is no part of a sequence constructor: a sort key, a
    /// parameter's default (XSLT 3.0 §19.8.9.1's sixth rule).
    outside: bool,
}

impl<'e> At<'e> {
    fn new(env: &'e Env, posture: Posture, kinds: Kinds) -> At<'e> {
        let mut cx = Ctx::new(env).at(posture, kinds);
        cx.extensions = true;
        At { cx, in_fork: false, iterate: Default::default(), group_posture: None, phase: None, outside: false }
    }

    fn at(&self, posture: Posture, kinds: Kinds) -> At<'e> {
        At { cx: self.cx.at(posture, kinds), ..self.clone() }
    }

    fn outside(&self) -> At<'e> {
        let mut a = At { outside: true, ..self.clone() };
        a.cx.after = None;
        a
    }

    fn typed(&self, more: Vec<(String, Ty)>) -> At<'e> {
        let mut a = self.clone();
        if !more.is_empty() {
            let mut t = (*self.cx.types).clone();
            t.extend(more);
            a.cx.types = Rc::new(t);
        }
        a
    }
}

/// How a body stands in the instruction that evaluates it.
#[derive(Clone, Copy, Default)]
struct Body {
    /// Evaluated more than once: a higher-order operand.
    higher_order: bool,
    /// In a focus of its own.
    new_focus: bool,
    /// An xsl:for-each-group's, over this select.
    group: Option<Verdict>,
}

const HIGHER: Body = Body { higher_order: true, new_focus: true, group: None };

fn refuse<T>(what: &str, why: impl std::fmt::Display) -> CResult<T> {
    Err(static_err("XTSE3430", format!("{what} is declared streamable but is not guaranteed-streamable: {why}")))
}

fn still(o: &[Operand]) -> bool {
    o.iter().all(|o| o.v.posture == Grounded && o.v.sweep == Motionless)
}

fn stuck(v: Verdict) -> bool {
    v.posture == Roaming || v.sweep == FreeRanging
}

/// Children an instruction reads for itself, none of its constructor's.
fn set_apart(n: NodeRef<'_>) -> bool {
    matches!(xsl_local(n), Some("param" | "sort" | "with-param" | "context-item" | "on-completion" | "catch" | "fallback"))
}

type VResult = CResult<Verdict>;
type Ops = CResult<Vec<Operand>>;

/// The walk: the compiler, whose reading of the stylesheet's attributes and
/// children it shares, and what the stylesheet declares.
struct Walk<'a, 'x> {
    c: &'x C<'a>,
    sheet: &'x Sheet<'a, 'x>,
    /// The modes taken as streamable; every mode when ALL.
    modes: Vec<String>,
    all: bool,
}

impl<'a> std::ops::Deref for Walk<'a, '_> {
    type Target = C<'a>;
    fn deref(&self) -> &C<'a> {
        self.c
    }
}

impl<'a> Walk<'a, '_> {
    /// An expression as the parser writes it, before the plan's compiler.
    fn sx(&self, text: &str) -> CResult<Sx> {
        match crate::parse::read_here(text, ReadOptions { mode: PegMode::XPath, xml11: false, v40: false, update: false }) {
            Ok((sx, _)) => Ok(sx),
            Err(e) => Err(static_err(&e.code, format!("{text:?}: {}", e.message))),
        }
    }

    /// The `as' attribute's type; none where there is none, or none the
    /// analysis has a word for.
    fn ty(&self, n: NodeRef<'_>) -> CResult<Option<Ty>> {
        Ok(match self.attr(n, "as")? {
            Some(t) => self.sx(&format!("() instance of {t}")).ok().and_then(|s| s.items().get(2).and_then(Ty::of)),
            None => None,
        })
    }

    /// The context of N's own expressions: AT's, with N's namespaces.
    fn on<'e>(&self, n: NodeRef<'_>, at: &At<'e>) -> Ctx<'e> {
        let mut cx = at.cx.outermost();
        cx.namespaces = Rc::new(namespaces(n));
        cx
    }

    /// Attribute LOCAL, an expression, as an operand; none when absent.
    fn sa_attr(&self, n: NodeRef<'_>, local: &str, usage: Usage, at: &At<'_>) -> Ops {
        Ok(match self.attr(n, local)? {
            Some(t) => vec![self.on(n, at).op(&self.sx(&t)?, usage)],
            None => Vec::new(),
        })
    }

    /// The expressions within a value template's curly brackets, usage
    /// absorption (XSLT 3.0 §19.8.7).
    fn sa_avt(&self, text: &str, n: NodeRef<'_>, at: &At<'_>) -> Ops {
        let cx = self.on(n, at);
        let mut ops = Vec::new();
        for p in parse_avt(text)? {
            if let Raw::Expr(e) = p {
                ops.push(cx.op(&self.sx(&e)?, Absorption));
            }
        }
        Ok(ops)
    }

    fn sa_avts(&self, n: NodeRef<'_>, locals: &[&str], at: &At<'_>) -> Ops {
        let mut ops = Vec::new();
        for l in locals {
            if let Some(t) = self.attr(n, l)? {
                ops.extend(self.sa_avt(&t, n, at)?);
            }
        }
        Ok(ops)
    }

    /// XSLT 3.0 §19.8.3: a sequence constructor under the general rules, its
    /// instructions transmitted, its text value templates absorbed. The
    /// operands are assessed in order: whether a preceding sibling consumes
    /// is asked by fn:accumulator-after (XSLT 3.0 §19.8.9.1's eighth rule).
    fn sa_body(&self, kids: &[NodeRef<'a>], at: &At<'_>, b: Body) -> VResult {
        let mut at = at.clone();
        if b.higher_order {
            at.cx = at.cx.under_higher_order();
        }
        if let Some(v) = b.group {
            at.cx.group = Some((v, at.cx.under));
        } else if b.new_focus {
            at.cx.group = at.cx.carried_group();
        }
        at.cx.after = if at.outside { None } else { at.phase.or(Some(After::Body)) };
        let mut ops = Vec::new();
        for k in kids {
            let here = self.sa_child(*k, &at)?;
            if here.iter().any(|o| o.v.sweep == Consuming) {
                at.cx.preceded = true;
            }
            ops.extend(here);
            // a typed variable is in scope for its following siblings
            if is_xsl(*k, "variable") {
                if let (Some(name), Some(t)) = (self.name_attr(*k, "name")?, self.ty(*k)?) {
                    at = at.typed(vec![(name, t)]);
                }
            }
        }
        Ok(general_rules(&ops, false))
    }

    fn sa_child(&self, k: NodeRef<'a>, at: &At<'_>) -> Ops {
        if k.kind() == NodeKind::Text {
            return if expand_text(k) { self.sa_avt(k.value().unwrap_or(""), k.parent().unwrap_or(k), at) } else { Ok(Vec::new()) };
        }
        if set_apart(k) {
            return Ok(Vec::new());
        }
        Ok(vec![operand(self.sa_instr(k, at)?, Transmission)])
    }

    /// N's sequence constructor.
    fn sa_constructor(&self, n: NodeRef<'a>, at: &At<'_>, b: Body) -> VResult {
        self.sa_body(&self.kids(n)?, at, b)
    }

    /// N's select attribute, or its sequence constructor where it has none.
    fn sa_select_or_body(&self, n: NodeRef<'a>, usage: Usage, at: &At<'_>) -> Ops {
        match self.attr(n, "select")? {
            Some(_) => self.sa_attr(n, "select", usage, at),
            None => Ok(vec![operand(self.sa_constructor(n, at, Body::default())?, usage)]),
        }
    }

    /// The same, nothing where N is empty.
    fn sa_source(&self, n: NodeRef<'a>, usage: Usage, at: &At<'_>) -> Ops {
        if self.attr(n, "select")?.is_none() && self.kids(n)?.is_empty() {
            return Ok(Vec::new());
        }
        self.sa_select_or_body(n, usage, at)
    }

    /// N's xsl:with-param children, each by its own type, else the target
    /// parameter's.
    fn sa_with_params(&self, n: NodeRef<'a>, targets: &[(String, Option<Ty>)], at: &At<'_>) -> Ops {
        let mut ops = Vec::new();
        for p in n.children().filter(|c| is_xsl(*c, "with-param")) {
            if !self.use_when(p)? {
                continue;
            }
            let name = self.name_attr(p, "name")?.unwrap_or_default();
            let own = self.attr(p, "as")?.is_some();
            let t = if own { self.ty(p)? } else { targets.iter().find(|(x, _)| *x == name).and_then(|(_, t)| t.clone()) };
            ops.extend(self.sa_source(p, type_usage(t.as_ref()), at)?);
        }
        Ok(ops)
    }

    /// N's xsl:sort children: the key assessed in AT's focus, the attributes'
    /// value templates outside it.
    fn sa_sorts(&self, n: NodeRef<'a>, v: Verdict, higher_order: bool, at: &At<'_>) -> Ops {
        let mut ops = Vec::new();
        let at = at.outside();
        let mut key = at.at(v.posture, v.kinds);
        if higher_order {
            key.cx = key.cx.under_higher_order();
        }
        for s in n.children().filter(|c| is_xsl(*c, "sort")) {
            let k = match self.attr(s, "select")? {
                None if self.kids(s)?.is_empty() => vec![key.cx.op(&Sx::form("context-item", vec![]), Absorption)],
                _ => self.sa_select_or_body(s, Absorption, &key)?,
            };
            ops.extend(k.into_iter().map(|o| o.higher_order(higher_order)));
            ops.extend(self.sa_avts(s, &["lang", "order", "collation", "stable", "case-order", "data-type"], &at)?);
        }
        Ok(ops)
    }

    fn has_sorts(&self, n: NodeRef<'a>) -> bool {
        n.children().any(|c| is_xsl(c, "sort"))
    }

    /// A reference to an attribute set not declared streamable roams
    /// (XSLT 3.0 §19.8.4.1).
    fn sa_sets(&self, n: NodeRef<'_>, names: Option<&str>) -> Ops {
        let mut ops = Vec::new();
        for s in self.sets(n, names)? {
            if !self.set_streamable(&s)? {
                ops.push(operand(ROAMING, Inspection));
            }
        }
        Ok(ops)
    }

    fn sets_named(&self, name: &str) -> CResult<Vec<NodeRef<'a>>> {
        let mut out = Vec::new();
        for d in self.sheet.decls.iter().filter(|d| is_xsl(d.el, "attribute-set")) {
            if self.name_attr(d.el, "name")?.as_deref() == Some(name) {
                out.push(d.el);
            }
        }
        Ok(out)
    }

    /// Does every declaration of the set say streamable="yes" (XSLT 3.0
    /// §10.2.3)?
    fn set_streamable(&self, name: &str) -> CResult<bool> {
        let ds = self.sets_named(name)?;
        for d in &ds {
            if !self.yes_attr(*d, "streamable", false)? {
                return Ok(false);
            }
        }
        Ok(!ds.is_empty())
    }

    /// XSLT 3.0 §19.8.4: the posture and sweep of an instruction or a literal
    /// result element, under AT.
    fn sa_instr(&self, n: NodeRef<'a>, at: &At<'_>) -> VResult {
        // XSLT 1.0 behaviour is roaming and free-ranging (XSLT 3.0 §3.9)
        if self.static_context(n).1.xpath10 {
            return Ok(ROAMING);
        }
        let gr = |ops: &[Operand]| Ok(general_rules(ops, false));
        let mut ops = Vec::new();
        let body = |at: &At<'_>, usage: Usage, b: Body| -> CResult<Operand> { Ok(operand(self.sa_constructor(n, at, b)?, usage).higher_order(b.higher_order)) };
        let dot = |at: &At<'_>, usage: Usage| at.cx.op(&Sx::form("context-item", vec![]), usage);
        let Some(local) = xsl_local(n) else {
            if extension_element(n) {
                return self.sa_fallbacks(n, at);
            }
            // a literal result element (XSLT 3.0 §19.8.4.1)
            for a in n.attributes() {
                if a.name().is_some_and(|q| q.namespace.as_deref() != Some(XSL_NS)) {
                    ops.extend(self.sa_avt(a.value().unwrap_or(""), n, at)?);
                }
            }
            ops.push(body(at, Absorption, Body::default())?);
            ops.extend(self.sa_sets(n, xsl_attr(n, "use-attribute-sets"))?);
            return gr(&ops);
        };
        match local {
            "text" => {
                let t: String = n.children().filter(|c| c.kind() == NodeKind::Text).filter_map(|c| c.value()).collect();
                if expand_text(n) {
                    ops.extend(self.sa_avt(&t, n, at)?);
                }
                gr(&ops)
            }
            "value-of" => {
                ops.extend(self.sa_select_or_body(n, Absorption, at)?);
                ops.extend(self.sa_avts(n, &["separator"], at)?);
                gr(&ops)
            }
            "sequence" | "on-empty" | "on-non-empty" | "break" => gr(&self.sa_source(n, Transmission, at)?),
            "copy-of" => gr(&self.sa_attr(n, "select", Absorption, at)?),
            "where-populated" => self.sa_constructor(n, at, Body::default()),
            "document" => gr(&[body(at, Absorption, Body::default())?]),
            "copy" => self.sa_copy(n, at),
            "variable" => {
                let usage = match (self.attr(n, "as")?, self.attr(n, "select")?) {
                    (Some(_), _) => type_usage(self.ty(n)?.as_ref()),
                    (None, Some(_)) => Navigation,
                    (None, None) => Absorption,
                };
                gr(&self.sa_source(n, usage, at)?)
            }
            "element" => {
                ops.extend(self.sa_avts(n, &["name", "namespace"], at)?);
                ops.push(body(at, Absorption, Body::default())?);
                ops.extend(self.sa_sets(n, self.attr(n, "use-attribute-sets")?.as_deref())?);
                gr(&ops)
            }
            "attribute" | "comment" | "processing-instruction" | "namespace" => {
                ops.extend(self.sa_avts(n, if local == "attribute" { &["name", "namespace", "separator"] } else if local == "comment" { &[] } else { &["name"] }, at)?);
                ops.extend(self.sa_source(n, Absorption, at)?);
                gr(&ops)
            }
            "message" => {
                ops.extend(self.sa_source(n, Absorption, at)?);
                ops.extend(self.sa_avts(n, &["terminate", "error-code"], at)?);
                gr(&ops)
            }
            "assert" => {
                ops.extend(self.sa_attr(n, "test", Inspection, at)?);
                ops.extend(self.sa_source(n, Absorption, at)?);
                ops.extend(self.sa_avts(n, &["error-code"], at)?);
                gr(&ops)
            }
            "result-document" => {
                ops.extend(self.sa_avts(n, &["href", "format", "method"], at)?);
                ops.push(body(at, Absorption, Body::default())?);
                gr(&ops)
            }
            "number" => {
                match self.attr(n, "value")? {
                    Some(_) => ops.extend(self.sa_attr(n, "value", Absorption, at)?),
                    None if self.attr(n, "select")?.is_some() => ops.extend(self.sa_attr(n, "select", Navigation, at)?),
                    None => ops.push(dot(at, Navigation)),
                }
                ops.extend(self.sa_avts(n, &["format"], at)?);
                for a in ["count", "from"] {
                    if let Some(p) = self.attr(n, a)? {
                        ops.push(operand(if self.on(n, at).motionless_pattern(&self.sx(&p)?) { STILL } else { ROAMING }, Inspection).higher_order(true));
                    }
                }
                gr(&ops)
            }
            "analyze-string" => {
                ops.extend(self.sa_attr(n, "select", Absorption, at)?);
                ops.extend(self.sa_avts(n, &["regex", "flags"], at)?);
                for k in self.kids(n)? {
                    if is_xsl(k, "matching-substring") || is_xsl(k, "non-matching-substring") {
                        ops.push(operand(self.sa_constructor(k, &at.at(Grounded, 0), HIGHER)?, Navigation).higher_order(true));
                    }
                }
                gr(&ops)
            }
            "perform-sort" => {
                ops.extend(self.sa_select_or_body(n, Navigation, at)?);
                let v = ops[0].v;
                ops.extend(self.sa_sorts(n, v, false, at)?);
                gr(&ops)
            }
            "merge" => self.sa_merge(n, at),
            "evaluate" => {
                ops.extend(self.sa_attr(n, "xpath", Absorption, at)?);
                ops.extend(self.sa_attr(n, "context-item", Navigation, at)?);
                ops.extend(self.sa_attr(n, "with-params", Navigation, at)?);
                ops.extend(self.sa_attr(n, "namespace-context", Inspection, at)?);
                ops.extend(self.sa_avts(n, &["base-uri", "schema-aware"], at)?);
                ops.extend(self.sa_with_params(n, &[], at)?);
                gr(&ops)
            }
            // XSLT 3.0 §19.8.4.23: entries alone are evaluated in one pass
            "map" => {
                let kids: Vec<NodeRef<'a>> = self.kids(n)?.into_iter().filter(|k| !is_xsl(*k, "fallback")).collect();
                if kids.is_empty() || !kids.iter().all(|k| is_xsl(*k, "map-entry")) {
                    return self.sa_body(&kids, at, Body::default());
                }
                let mut sweep = Motionless;
                for k in kids {
                    let v = self.sa_instr(k, at)?;
                    if stuck(v) {
                        return Ok(ROAMING);
                    }
                    sweep = sweep.max(v.sweep);
                }
                Ok(verdict(Grounded, sweep, 0))
            }
            "map-entry" => {
                ops.extend(self.sa_attr(n, "key", Absorption, at)?);
                ops.extend(self.sa_source(n, Navigation, at)?);
                gr(&ops)
            }
            "try" => {
                ops.extend(self.sa_select_or_body(n, Transmission, at)?);
                for k in self.kids(n)?.into_iter().filter(|k| is_xsl(*k, "catch")) {
                    ops.extend(self.sa_select_or_body(k, Transmission, at)?.into_iter().map(Operand::choice));
                }
                gr(&ops)
            }
            "if" => {
                ops.extend(self.sa_attr(n, "test", Inspection, at)?);
                ops.push(body(at, Transmission, Body::default())?);
                gr(&ops)
            }
            "choose" => {
                for k in self.kids(n)? {
                    if is_xsl(k, "when") || is_xsl(k, "otherwise") {
                        ops.extend(self.sa_attr(k, "test", Inspection, at)?);
                        ops.push(operand(self.sa_constructor(k, at, Body::default())?, Transmission).choice());
                    }
                }
                gr(&ops)
            }
            "next-iteration" => gr(&self.sa_with_params(n, &at.iterate, at)?),
            "apply-imports" | "next-match" => {
                ops.push(dot(at, Absorption));
                ops.extend(self.sa_with_params(n, &[], at)?);
                gr(&ops)
            }
            "call-template" => self.sa_call_template(n, at),
            "apply-templates" => {
                let select = match self.attr(n, "select")? {
                    Some(t) => self.on(n, at).op(&self.sx(&t)?, Absorption),
                    None => self.on(n, at).op(&Sx::form("child", vec![Sx::Kw("node")]), Absorption),
                };
                ops.push(select);
                if select.v.posture == Grounded {
                    ops.extend(self.sa_with_params(n, &[], at)?);
                    ops.extend(self.sa_sorts(n, select.v, false, at)?);
                    return gr(&ops);
                }
                if self.has_sorts(n) || !self.mode_streamable(n)? || matches!(select.v.posture, Climbing | Crawling) {
                    return Ok(ROAMING);
                }
                ops.extend(self.sa_with_params(n, &[], at)?);
                gr(&ops)
            }
            "for-each" => {
                let v = self.sa_focus(n, at)?;
                if v.posture == Grounded {
                    ops.push(operand(v, Inspection));
                    ops.push(body(&at.at(Grounded, v.kinds), Transmission, HIGHER)?);
                    ops.extend(self.sa_sorts(n, v, true, at)?);
                    return gr(&ops);
                }
                if self.has_sorts(n) {
                    return Ok(ROAMING);
                }
                Ok(over(v, self.sa_constructor(n, &at.at(v.posture, v.kinds), HIGHER)?))
            }
            "for-each-group" => self.sa_group(n, at),
            "iterate" => self.sa_iterate(n, at),
            "fork" => self.sa_fork(n, at),
            "source-document" => self.sa_source_document(n, at),
            // no instruction this processor knows: its fallbacks' content
            // (XSLT 3.0 §19.8.4.2)
            "fallback" => Ok(STILL),
            _ => self.sa_fallbacks(n, at),
        }
    }

    fn sa_fallbacks(&self, n: NodeRef<'a>, at: &At<'_>) -> VResult {
        let mut kids = Vec::new();
        for f in n.children().filter(|c| is_xsl(*c, "fallback")) {
            kids.extend(self.kids(f)?);
        }
        self.sa_body(&kids, at, Body::default())
    }

    /// N's select as the focus of a body: not an operand of its own.
    fn sa_focus(&self, n: NodeRef<'a>, at: &At<'_>) -> VResult {
        let mut cx = self.on(n, at);
        cx.root = 0;
        Ok(match self.attr(n, "select")? {
            Some(t) => cx.of(&self.sx(&t)?),
            None => ROAMING,
        })
    }

    /// Is the mode an xsl:apply-templates names declared streamable
    /// (#current counts as one: XSLT 3.0 §19.8.4.5's note)?
    fn mode_streamable(&self, n: NodeRef<'_>) -> CResult<bool> {
        Ok(match self.mode_ref(n, self.attr(n, "mode")?.as_deref())? {
            ModeRef::Current => true,
            ModeRef::Named(i) => self.all || self.modes.contains(&self.c.modes[i]),
        })
    }

    /// XSLT 3.0 §19.8.4.12. With a select, as xsl:for-each reads its own: the
    /// body in the select's focus, the wider sweep, the copy grounded (the
    /// section's note would refuse what the suite's si-copy cases stream).
    fn sa_copy(&self, n: NodeRef<'a>, at: &At<'_>) -> VResult {
        let sets = self.sa_sets(n, self.attr(n, "use-attribute-sets")?.as_deref())?;
        if self.attr(n, "select")?.is_none() {
            let mut ops = vec![at.cx.op(&Sx::form("context-item", vec![]), Inspection), operand(self.sa_constructor(n, at, Body::default())?, Absorption)];
            ops.extend(sets);
            return Ok(general_rules(&ops, false));
        }
        let v = self.sa_focus(n, at)?;
        if v.posture == Grounded {
            let b = self.sa_constructor(n, &at.at(Grounded, v.kinds), Body { higher_order: false, ..HIGHER })?;
            let mut ops = vec![operand(v, Inspection), operand(b, Absorption)];
            ops.extend(sets);
            return Ok(general_rules(&ops, false));
        }
        let b = self.sa_constructor(n, &at.at(v.posture, v.kinds), HIGHER)?;
        if stuck(b) || !sets.is_empty() || v.posture == Crawling && b.sweep == Consuming {
            return Ok(ROAMING);
        }
        Ok(verdict(Grounded, v.sweep.max(b.sweep), 0))
    }

    /// XSLT 3.0 §19.8.4.9.
    fn sa_call_template(&self, n: NodeRef<'a>, at: &At<'_>) -> VResult {
        let name = self.name_attr(n, "name")?.unwrap_or_default();
        let target = match self.named.get(&name) {
            Some(i) => self.sheet.decls.iter().filter(|d| is_xsl(d.el, "template")).nth(*i).map(|d| d.el),
            None => None,
        };
        let mut params = Vec::new();
        let mut ops = Vec::new();
        let mut usage = Some(Navigation);
        if let Some(t) = target {
            for k in self.kids(t)? {
                if is_xsl(k, "param") {
                    params.push((self.name_attr(k, "name")?.unwrap_or_default(), self.ty(k)?));
                } else if is_xsl(k, "context-item") {
                    usage = (self.attr(k, "use")?.as_deref().map(str::trim) != Some("absent")).then_some(type_usage(self.ty(k)?.as_ref()));
                }
            }
        }
        if let Some(u) = usage {
            ops.push(at.cx.op(&Sx::form("context-item", vec![]), u));
        }
        ops.extend(self.sa_with_params(n, &params, at)?);
        Ok(general_rules(&ops, false))
    }

    /// XSLT 3.0 §19.8.4.19, its six cases in order.
    fn sa_group(&self, n: NodeRef<'a>, at: &At<'_>) -> VResult {
        let in_fork = at.in_fork;
        let mut at = At { in_fork: false, ..at.clone() };
        let v = self.sa_focus(n, &at)?;
        at.group_posture = Some(v.posture);
        let by = self.attr(n, "group-by")?.is_some();
        let body = Body { higher_order: true, new_focus: false, group: Some(v) };
        let inside = at.at(v.posture, v.kinds);
        let mut key = self.sa_attr(n, "group-by", Absorption, &inside)?;
        key.extend(self.sa_attr(n, "group-adjacent", Absorption, &inside)?);
        if v.posture == Grounded {
            let mut ops = vec![operand(v, Inspection)];
            ops.extend(self.sa_avts(n, &["collation"], &at)?);
            ops.extend(key);
            ops.extend(self.sa_sorts(n, v, true, &at)?);
            ops.push(operand(self.sa_constructor(n, &inside, body)?, Transmission).higher_order(true));
            return Ok(general_rules(&ops, false));
        }
        if by && !in_fork || key.iter().any(|k| k.v.sweep != Motionless) || self.has_sorts(n) && !in_fork {
            return Ok(ROAMING);
        }
        for a in ["group-starting-with", "group-ending-with"] {
            if let Some(p) = self.attr(n, a)? {
                if !self.on(n, &at).motionless_pattern(&self.sx(&p)?) {
                    return Ok(ROAMING);
                }
            }
        }
        Ok(over(v, self.sa_constructor(n, &inside, body)?))
    }

    /// XSLT 3.0 §19.8.4.20, its cases in order; where they answer roaming,
    /// its content read as the sequence constructor it also is (XSLT 3.0
    /// §16.1).
    fn sa_fork(&self, n: NodeRef<'a>, at: &At<'_>) -> VResult {
        let kids = self.kids(n)?;
        if let Some(g) = kids.iter().find(|k| is_xsl(**k, "for-each-group")) {
            return self.sa_instr(*g, &At { in_fork: true, ..at.clone() });
        }
        let mut sweep = Motionless;
        for k in kids.iter().filter(|k| is_xsl(**k, "sequence")) {
            let v = self.sa_instr(*k, at)?;
            if v.posture != Grounded {
                return self.sa_body(&kids, at, Body::default());
            }
            sweep = sweep.max(v.sweep);
        }
        Ok(verdict(Grounded, sweep, 0))
    }

    /// XSLT 3.0 §19.8.4.22, its five cases in order.
    fn sa_iterate(&self, n: NodeRef<'a>, at: &At<'_>) -> VResult {
        let v = self.sa_focus(n, at)?;
        let (mut params, mut types, mut named, mut done) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        for k in self.kids(n)? {
            if is_xsl(k, "param") {
                params.extend(self.sa_source(k, Navigation, &at.outside())?);
                let (name, t) = (self.name_attr(k, "name")?.unwrap_or_default(), self.ty(k)?);
                named.extend(t.clone().map(|t| (name.clone(), t)));
                types.push((name, t));
            } else if is_xsl(k, "on-completion") {
                done.push(k);
            }
        }
        let inner = At { iterate: Rc::new(types), ..at.typed(named) };
        let mut ends = Vec::new();
        for k in done {
            ends.extend(self.sa_source(k, Transmission, &inner.at(Roaming, 0))?);
        }
        if v.posture == Grounded {
            let mut ops = vec![operand(v, Inspection)];
            ops.extend(params);
            ops.push(operand(self.sa_constructor(n, &inner.at(Grounded, v.kinds), HIGHER)?, Transmission).higher_order(true));
            ops.extend(ends);
            return Ok(general_rules(&ops, false));
        }
        if !still(&params) || !still(&ends) {
            return Ok(ROAMING);
        }
        Ok(over(v, self.sa_constructor(n, &inner.at(v.posture, v.kinds), HIGHER)?))
    }

    /// XSLT 3.0 §19.8.4.25, and XSLT 3.0 §15.4's guarantee for a source
    /// declared streamable.
    fn sa_merge(&self, n: NodeRef<'a>, at: &At<'_>) -> VResult {
        let mut grounded = true;
        for s in self.kids(n)?.into_iter().filter(|k| is_xsl(*k, "merge-source")) {
            let item = self.sa_attr(s, "for-each-item", Inspection, at)?;
            let source = self.sa_attr(s, "for-each-source", Inspection, at)?;
            if self.yes_attr(s, "streamable", false)? {
                let what = "xsl:merge-source streamable=\"yes\"";
                if source.is_empty() {
                    return refuse(what, "it has no for-each-source attribute (XSLT 3.0 §15.4)");
                }
                if self.yes_attr(s, "sort-before-merge", false)? {
                    return refuse(what, "it has sort-before-merge=\"yes\" (XSLT 3.0 §15.4)");
                }
                let v = self.sa_focus(s, &at.at(Striding, DOCUMENT))?;
                if !matches!(v.posture, Striding | Grounded) || v.sweep == FreeRanging {
                    return refuse(what, format!("its select is {} and {} from a striding document node (XSLT 3.0 §15.4)", v.posture.name(), v.sweep.name()));
                }
            }
            grounded &= still(&item) && still(&source) && (!item.is_empty() || !source.is_empty() || still(&self.sa_attr(s, "select", Inspection, at)?));
        }
        // what the action declares streamable is judged wherever it stands
        for k in self.kids(n)?.into_iter().filter(|k| is_xsl(*k, "merge-action") && self.declares_document(*k)) {
            self.sa_constructor(k, &at.at(Grounded, NODES), HIGHER)?;
        }
        Ok(if grounded { STILL } else { ROAMING })
    }

    /// XSLT 3.0 §19.8.4.37, and XSLT 3.0 §18.1's guarantee: a streamable
    /// one's constructor is grounded, its context a striding document node.
    fn sa_source_document(&self, n: NodeRef<'a>, at: &At<'_>) -> VResult {
        let streamable = self.yes_attr(n, "streamable", false)?;
        let b = self.sa_constructor(n, &at.at(if streamable { Striding } else { Grounded }, DOCUMENT), Body { higher_order: false, ..HIGHER })?;
        if streamable && b.posture != Grounded {
            return refuse("xsl:source-document streamable=\"yes\"", format!("its sequence constructor is {}, not grounded: it would return streamed nodes (XSLT 3.0 §18.1)", b.posture.name()));
        }
        if at.group_posture.is_some_and(|p| p != Grounded) && self.reads_outer_group(n)? {
            return Ok(ROAMING);
        }
        Ok(verdict(Grounded, general_rules(&self.sa_avts(n, &["href"], at)?, false).sweep, 0))
    }

    /// Does N's content read the current group outside any grouping of its
    /// own?
    fn reads_outer_group(&self, n: NodeRef<'a>) -> CResult<bool> {
        for k in n.children() {
            if k.kind() == NodeKind::Text && expand_text(k) && k.value().is_some_and(|t| t.contains("current-group")) {
                return Ok(true);
            }
            if k.kind() != NodeKind::Element || is_xsl(k, "for-each-group") || !self.use_when(k)? {
                continue;
            }
            for a in n.attributes().chain(k.attributes()).filter_map(|a| a.value()).filter(|v| v.contains("current-group") || v.contains("current-merge-group")) {
                // an expression, or a value template around one
                let found = match self.sx(a) {
                    Ok(sx) => reads_group(&sx),
                    Err(_) => parse_avt(a)?.iter().any(|p| matches!(p, Raw::Expr(e) if self.sx(e).is_ok_and(|s| reads_group(&s)))),
                };
                if found {
                    return Ok(true);
                }
            }
            if self.reads_outer_group(k)? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Does N hold an xsl:source-document or xsl:merge-source declared
    /// streamable?
    fn declares_document(&self, n: NodeRef<'a>) -> bool {
        n.descendants().into_iter().any(|k| (is_xsl(k, "source-document") || is_xsl(k, "merge-source")) && self.yes_attr(k, "streamable", false).unwrap_or(false))
    }

    // -----------------------------------------------------------------
    // the guarantees (XSLT 3.0 §19.10)

    fn env(&self) -> CResult<Env> {
        let mut env = Env::default();
        for (uri, local, i) in &self.sheet.functions {
            let el = self.sheet.decls[*i].el;
            let mut params = Vec::new();
            for p in self.kids(el)?.into_iter().filter(|k| is_xsl(*k, "param")) {
                params.push(self.ty(p)?);
            }
            env.functions.push(FnInfo { uri: uri.clone(), local: local.clone(), category: self.category(el)?, params });
        }
        Ok(env)
    }

    /// XSLT 3.0 §19.8.5: a category in a namespace this processor does not
    /// know is unclassified.
    fn category(&self, el: NodeRef<'a>) -> CResult<Category> {
        Ok(self.attr(el, "streamability")?.and_then(|s| Category::named(s.trim())).unwrap_or(Category::Unclassified))
    }

    fn param_types(&self, el: NodeRef<'a>) -> CResult<Vec<(String, Ty)>> {
        let mut out = Vec::new();
        for p in self.kids(el)?.into_iter().filter(|k| is_xsl(*k, "param")) {
            if let (Some(n), Some(t)) = (self.name_attr(p, "name")?, self.ty(p)?) {
                out.push((n, t));
            }
        }
        Ok(out)
    }

    /// XSLT 3.0 §6.6.4: a template rule of a streamable mode has a motionless
    /// pattern and parameter defaults, and a constructor that is not
    /// free-ranging and whose result, adjusted to the declared type, is
    /// grounded.
    fn check_template(&self, r: &Rule<'a>, env: &Env) -> CResult<()> {
        let (el, sx) = (r.el, &r.pattern);
        let what = format!("the template rule match=\"{}\" of streamable mode {}", r.text, r.mode);
        let base = At::new(env, Striding, NODES);
        if !self.on(el, &base).motionless_pattern(sx) {
            return refuse(&what, "its match pattern is not motionless (XSLT 3.0 §19.8.10)");
        }
        if self.sheet.simplified.is_some_and(|s| s.is_same(&el)) {
            let v = self.sa_instr(el, &base.at(Striding, DOCUMENT))?;
            return if v.sweep == FreeRanging { refuse(&what, "its sequence constructor is free-ranging") } else { Ok(()) };
        }
        let at = base.at(Striding, pattern_kinds(sx)).typed(self.param_types(el)?);
        for p in self.kids(el)?.into_iter().filter(|k| is_xsl(*k, "param")) {
            if self.sa_source(p, Navigation, &at.outside())?.iter().any(|o| o.v.sweep != Motionless) {
                return refuse(&what, format!("the default value of xsl:param {} is not motionless", self.name_attr(p, "name")?.unwrap_or_default()));
            }
        }
        let v = self.sa_constructor(el, &at, Body::default())?;
        if v.sweep == FreeRanging {
            return refuse(&what, "its sequence constructor is free-ranging");
        }
        if type_adjusted(v, self.ty(el)?.as_ref()).posture != Grounded {
            return refuse(&what, format!("its sequence constructor is {}: it would return streamed nodes", v.posture.name()));
        }
        Ok(())
    }

    /// XSLT 3.0 §10.3.5 and §19.8.5: the signature, the references to the
    /// streaming parameter, and the body by the category.
    fn check_function(&self, el: NodeRef<'a>, env: &Env) -> CResult<()> {
        let category = self.category(el)?;
        if category == Category::Unclassified {
            return Ok(());
        }
        let said = self.attr(el, "streamability")?.unwrap_or_default();
        let name = self.attr(el, "name")?.unwrap_or_default();
        let Some(first) = self.kids(el)?.into_iter().find(|k| is_xsl(*k, "param")) else {
            return Err(static_err("XTSE3155", format!("xsl:function {name} has no xsl:param children but streamability=\"{said}\"")));
        };
        let what = format!("xsl:function {name} (streamability=\"{said}\")");
        let t = self.ty(first)?;
        let plural = t.as_ref().is_none_or(|t| t.plural);
        if plural && category != Category::Absorbing {
            return refuse(&what, "the declared type of its streaming parameter permits more than one node");
        }
        let kinds = t.as_ref().map_or(NODES, Ty::kinds);
        let v = match category {
            Category::Absorbing => verdict(Striding, if plural { Consuming } else { Motionless }, kinds),
            Category::Ascent => verdict(Climbing, Motionless, kinds),
            _ => verdict(Striding, Motionless, kinds),
        };
        let mut at = At::new(env, Roaming, NODES).typed(self.param_types(el)?);
        at.cx.bound = Rc::new(vec![Bound { name: self.name_attr(first, "name")?.unwrap_or_default(), v, each: false }]);
        let r = type_adjusted(self.sa_constructor(el, &at, Body::default())?, self.ty(el)?.as_ref());
        let fits = match category {
            Category::Absorbing => r.posture == Grounded && r.sweep != FreeRanging,
            Category::Inspection => r.posture == Grounded && r.sweep == Motionless,
            // a grounded body returns no streamed node, which the filter
            // and ascent categories admit and the descent ones do not
            Category::Filter => matches!(r.posture, Striding | Grounded) && r.sweep == Motionless,
            Category::ShallowDescent => r.posture == Striding && r.sweep != FreeRanging,
            Category::DeepDescent => r.posture == Crawling && r.sweep != FreeRanging,
            Category::Ascent => matches!(r.posture, Climbing | Grounded) && r.sweep == Motionless,
            Category::Unclassified => true,
        };
        if !fits {
            return refuse(&what, format!("its body is {} and {}, which the category does not permit", r.posture.name(), r.sweep.name()));
        }
        Ok(())
    }

    fn check_functions(&self, env: &Env) -> CResult<()> {
        self.sheet.functions.iter().try_for_each(|(_, _, i)| self.check_function(self.sheet.decls[*i].el, env))
    }

    /// XSLT 3.0 §10.2.3 and §19.8.6: every xsl:attribute of a streamable set
    /// is motionless, and the sets it uses are streamable (XTSE0730).
    fn check_attribute_sets(&self, env: &Env) -> CResult<()> {
        for el in self.sheet.decls.iter().map(|d| d.el).filter(|e| is_xsl(*e, "attribute-set")) {
            if !self.yes_attr(el, "streamable", false)? {
                continue;
            }
            let name = self.attr(el, "name")?.unwrap_or_default();
            for used in self.sets(el, self.attr(el, "use-attribute-sets")?.as_deref())? {
                if !self.set_streamable(&used)? {
                    return Err(static_err("XTSE0730", format!("xsl:attribute-set {name} specifies streamable=\"yes\" but uses {used}, which does not")));
                }
            }
            for k in self.kids(el)?.into_iter().filter(|k| is_xsl(*k, "attribute")) {
                let v = self.sa_instr(k, &At::new(env, Striding, NODES).outside())?;
                if v.sweep != Motionless {
                    return refuse(&format!("xsl:attribute-set {name}"), format!("one of its xsl:attribute instructions is {}, not motionless (XSLT 3.0 §19.8.6)", v.sweep.name()));
                }
            }
        }
        Ok(())
    }

    /// XSLT 3.0 §18.2.9: motionless patterns, a grounded and motionless
    /// initial value and rules, each adjusted to the declared type, which is
    /// $value's too.
    fn check_accumulators(&self, env: &Env) -> CResult<()> {
        for el in self.sheet.decls.iter().map(|d| d.el).filter(|e| is_xsl(*e, "accumulator")) {
            if !self.yes_attr(el, "streamable", false)? {
                continue;
            }
            let t = self.ty(el)?;
            let what = format!("xsl:accumulator {}", self.attr(el, "name")?.unwrap_or_default());
            let base = At::new(env, Striding, DOCUMENT).typed(t.clone().map(|t| ("value".to_string(), t)).into_iter().collect());
            let judge = |ops: Vec<Operand>, part: String| -> CResult<()> {
                for o in ops {
                    let v = type_adjusted(o.v, t.as_ref());
                    if v.posture != Grounded || v.sweep != Motionless {
                        return refuse(&what, format!("{part} is {} and {}, not grounded and motionless", v.posture.name(), v.sweep.name()));
                    }
                }
                Ok(())
            };
            judge(self.sa_attr(el, "initial-value", Navigation, &base.outside())?, "its initial-value".into())?;
            for r in self.kids(el)?.into_iter().filter(|k| is_xsl(*k, "accumulator-rule")) {
                let m = self.attr(r, "match")?.unwrap_or_default();
                let sx = self.sx(&m)?;
                if !self.on(r, &base).motionless_pattern(&sx) {
                    return refuse(&what, format!("the pattern {m} of an xsl:accumulator-rule is not motionless (XSLT 3.0 §19.8.10)"));
                }
                let phase = if self.attr(r, "phase")?.as_deref().map(str::trim) == Some("end") { After::End } else { After::Start };
                let mut at = base.at(Striding, pattern_kinds(&sx));
                at.phase = Some(phase);
                at.cx.after = Some(phase);
                judge(self.sa_source(r, Navigation, &at)?, format!("the rule for {m}"))?;
            }
        }
        Ok(())
    }

    /// An xsl:source-document declared streamable may stand under any
    /// declaration; its rule judges it when the body that holds it is
    /// assessed, under that declaration's own context, roaming (XSLT 3.0
    /// §19.5).
    fn check_documents(&self, env: &Env) -> CResult<()> {
        for el in self.sheet.decls.iter().map(|d| d.el).chain(self.sheet.simplified) {
            let held = match xsl_local(el) {
                Some("template" | "variable" | "param") => true,
                Some("function") => self.sheet.functions.iter().any(|(_, _, i)| self.sheet.decls[*i].el.is_same(&el)),
                None => self.sheet.simplified.is_some_and(|s| s.is_same(&el)),
                _ => false,
            };
            if !held || !self.declares_document(el) {
                continue;
            }
            let at = At::new(env, Roaming, NODES);
            if xsl_local(el).is_none() {
                self.sa_instr(el, &at)?;
            } else {
                self.sa_constructor(el, &at, Body::default())?;
            }
        }
        Ok(())
    }

    /// The template rules of the modes taken as streamable, each with the
    /// mode it is judged in; a rule of mode #all belongs to every one. A
    /// pattern's alternatives are a rule each (XSLT 3.0 §6.5), with a context
    /// item type of its own.
    fn rules(&self) -> CResult<Vec<Rule<'a>>> {
        fn alternatives(sx: Sx, out: &mut Vec<Sx>) {
            match sx {
                Sx::List(mut v) if v.len() == 3 && v[0] == Sx::Kw("union") => {
                    let last = v.pop().expect("three");
                    alternatives(v.pop().expect("three"), out);
                    alternatives(last, out);
                }
                x => out.push(x),
            }
        }
        let mut out = Vec::new();
        let here = |m: &str| self.all || m == "#all" && !self.modes.is_empty() || self.modes.iter().any(|x| x == m);
        for el in self.sheet.decls.iter().map(|d| d.el).filter(|e| is_xsl(*e, "template")) {
            let Some(text) = self.attr(el, "match")? else { continue };
            let mut patterns = Vec::new();
            alternatives(self.sx(&text)?, &mut patterns);
            for mode in self.template_modes(el)? {
                if here(&mode) {
                    out.extend(patterns.iter().map(|p| Rule { el, mode: mode.clone(), text: text.clone(), pattern: p.clone() }));
                }
            }
        }
        // a simplified stylesheet module is one rule for / (XSLT 3.0 §3.8)
        if let Some(el) = self.sheet.simplified {
            if here("#unnamed") {
                out.push(Rule { el, mode: "#unnamed".into(), text: "/".into(), pattern: self.sx("/")? });
            }
        }
        Ok(out)
    }
}

/// One template rule: its element, a mode it is in, its match attribute and
/// the alternative of it that the rule is.
struct Rule<'a> {
    el: NodeRef<'a>,
    mode: String,
    text: String,
    pattern: Sx,
}

/// An instruction whose body is evaluated in its streamed select's focus
/// (the last case of XSLT 3.0 §19.8.4.18, §19.8.4.19 and §19.8.4.22).
fn over(v: Verdict, b: Verdict) -> Verdict {
    if v.posture == Crawling && b.sweep == Consuming {
        ROAMING
    } else {
        verdict(b.posture, v.sweep.max(b.sweep), b.kinds)
    }
}

impl<'a> C<'a> {
    /// The modes an xsl:mode declares streamable="yes", by name.
    pub(super) fn streamable_modes(&self, decls: &[Decl<'a>]) -> CResult<Vec<String>> {
        let mut out: Vec<String> = Vec::new();
        for el in decls.iter().map(|d| d.el).filter(|e| is_xsl(*e, "mode")) {
            let name = match self.attr(el, "name")? {
                Some(n) => self.mode_name(el, &n)?,
                None => "#unnamed".to_string(),
            };
            if let Some(v) = self.attr(el, "streamable")? {
                out.retain(|m| *m != name);
                if yes_no(&v, "streamable")? {
                    out.push(name);
                }
            }
        }
        Ok(out)
    }

    /// XSLT 3.0 §19.10's guarantee, or its refusal; nothing is read where the
    /// stylesheet declares nothing streamable.
    pub(super) fn check_streamability(&self, sheet: &Sheet<'a, '_>) -> CResult<()> {
        let modes = self.streamable_modes(sheet.decls)?;
        let roots = sheet.decls.iter().map(|d| d.el).chain(sheet.simplified);
        let says = |e: NodeRef<'a>| ["streamable", "_streamable", "streamability", "_streamability"].iter().any(|a| plain_attr(e, a).is_some());
        if modes.is_empty() && !roots.into_iter().any(|r| says(r) || r.descendants().into_iter().any(says)) {
            return Ok(());
        }
        let w = Walk { c: self, sheet, modes, all: false };
        let env = w.env()?;
        for r in w.rules()? {
            w.check_template(&r, &env)?;
        }
        w.check_functions(&env)?;
        w.check_attribute_sets(&env)?;
        w.check_accumulators(&env)?;
        w.check_documents(&env)
    }

    /// Every construct's verdict alone: what the stylesheet declares
    /// streamable, then each template rule as if every mode were.
    pub(super) fn report_streamability(&self, sheet: &Sheet<'a, '_>) -> CResult<Vec<Verdicts>> {
        let mut rows = Vec::new();
        let mut row = |declared: bool, mode: &str, pattern: Option<String>, r: CResult<()>| rows.push(Verdicts { declared, mode: mode.to_string(), pattern, refusal: r.err().map(|e| format!("{} {}", e.code, e.message)) });
        for all in [false, true] {
            let w = Walk { c: self, sheet, modes: self.streamable_modes(sheet.decls)?, all };
            let env = w.env()?;
            for r in w.rules()? {
                row(!all, &r.mode, Some(r.text.clone()), w.check_template(&r, &env));
            }
            if !all {
                row(true, "functions", None, w.check_functions(&env));
                row(true, "attribute sets", None, w.check_attribute_sets(&env));
                row(true, "accumulators", None, w.check_accumulators(&env));
                row(true, "source documents", None, w.check_documents(&env));
            }
        }
        Ok(rows)
    }
}
