//! The XPath mode's 4.0 actions (cl plan-0360): actions.lisp's arms for the
//! productions only the XPath grammars define, as the CL reader's XPath
//! mode reads them under :4.0 (PARSE-XPATH-40) — [XPath] with its namespace
//! prolog (XPATH-NAMESPACE-PROLOG) and the draft's ForExpr and LetExpr
//! (XPATH-40-FOR-LET, XPATH-40-FOR-BINDING), src/parser's (:for IN-CLAUSES
//! BODY) and (:let IN-CLAUSES BODY), each in-clause built by the owner the
//! XPath grammar builds it through (PARSER:BINDING-FORM,
//! PARSER:FOR-BINDING-40). Every other node of the XPath 4.0 table is keyed
//! as XQuery's tables key it ([`grammar_xpath40::p`]), so the XQuery
//! actions read it. Only an XPath reading under 4.0 reaches here
//! ([`crate::peg::Peg::read_xpath_40`]).

use super::super::grammar40::p as q;
use super::super::grammar_xpath40::p as x;
use super::super::grammar_xpath40::FIRST_XPATH_KEY;
use super::{err, form, kw, ReadError, Reader, R};
use crate::peg::Node;
use crate::sx::Sx;

/// The reserved namespace URIs and prefixes of XQST0070
/// (REQUIRE-UNRESERVED-NAMESPACE-BINDINGS).
const XML_NS: &str = "http://www.w3.org/XML/1998/namespace";
const XMLNS_NS: &str = "http://www.w3.org/2000/xmlns/";

/// PARSER:BINDING-FORM: (:binding NAME EXPR [:type TYPE]).
fn binding_form(name: Sx, expr: Sx, ty: Option<Sx>) -> Sx {
    let mut v = vec![name, expr];
    if let Some(t) = ty {
        v.push(kw("type"));
        v.push(t);
    }
    form("binding", v)
}

impl Reader<'_> {
    /// Is N's production one only the XPath grammars define?
    pub(crate) fn xpath_only(n: &Node) -> bool {
        n.prod >= FIRST_XPATH_KEY
    }

    /// The XPath-only productions' actions (DEFINE-ACTION-XPATH-31's arms
    /// that read the draft), then the pass-through rule.
    pub(crate) fn transform_xpath40(&mut self, n: &Node) -> R {
        let pr = n.prod;
        if pr == x::XPath {
            if n.child(x::DefaultElementNamespaceDecl).is_some() || n.child(q::NamespaceDecl).is_some() {
                return self.xpath_namespace_prolog(n);
            }
            return self.transform(n.child(q::Expr).unwrap());
        }
        if pr == x::ForExpr || pr == x::LetExpr {
            return self.xpath_40_for_let(n);
        }
        let subs = Self::subs(n);
        if subs.len() == 1 && !n.kids.iter().any(|k| matches!(k, crate::peg::Kid::T(..))) {
            return self.transform(subs[0]);
        }
        self.unsupported(n)
    }

    /// XPATH-NAMESPACE-PROLOG: the IR of an [XPath] that opens with
    /// namespace declarations, src/parser's (:in-scope-namespaces ((PREFIX .
    /// URI) …) (:default-element-namespace URI EXPR)), each wrapper only when
    /// there is something to say. spec:xpath-40#namespace-declarations
    /// “Namespace Declarations”: `The namespace URI specified in a namespace
    /// declaration must not be http://www.w3.org/XML/1998/namespace or
    /// http://www.w3.org/2000/xmlns/, and the namespace prefix must not be
    /// xml or xmlns [err:XQST0070]. The namespace prefixes defined in
    /// namespace declarations must be distinct [err:XQST0033].' A declared
    /// prefix is taken out of the host's namespaces while the expression is
    /// read, so a variable it prefixes stays lexical.
    fn xpath_namespace_prolog(&mut self, n: &Node) -> R {
        let mut bindings: Vec<(String, String)> = Vec::new();
        for d in n.children(q::NamespaceDecl) {
            bindings.push((self.op_text(d.child(q::NCName).unwrap()), self.uri_literal_text(d.child(q::URILiteral).unwrap())?));
        }
        for (prefix, uri) in &bindings {
            if prefix == "xml" || prefix == "xmlns" || uri == XML_NS || uri == XMLNS_NS {
                return err("XQST0070", format!("the prolog binds the prefix {prefix} to {uri:?}, a reserved prefix or namespace"));
            }
        }
        for (i, (prefix, _)) in bindings.iter().enumerate() {
            if bindings[i + 1..].iter().any(|(p, _)| p == prefix) {
                return err("XQST0033", format!("the prolog binds the prefix {prefix} more than once"));
            }
        }
        let saved = self.ns.clone();
        self.ns.retain(|(p, _)| !bindings.iter().any(|(b, _)| b == p));
        let ir = self.transform(n.child(q::Expr).unwrap());
        self.ns = saved;
        let mut ir = ir?;
        if let Some(d) = n.child(x::DefaultElementNamespaceDecl) {
            ir = form("default-element-namespace", vec![Sx::Str(self.uri_literal_text(d.child(q::URILiteral).unwrap())?), ir]);
        }
        if !bindings.is_empty() {
            ir = form("in-scope-namespaces", vec![Sx::List(bindings.into_iter().map(|(p, u)| Sx::pair(Sx::Str(p), Sx::Str(u))).collect()), ir]);
        }
        Ok(ir)
    }

    /// XPATH-40-FOR-LET: the draft's ForExpr ::= ForClause ForLetReturn or
    /// LetExpr ::= LetClause ForLetReturn, ForLetReturn ::= ForExpr | LetExpr
    /// | ("return" ExprSingle) — (:for IN-CLAUSES BODY) or (:let IN-CLAUSES
    /// BODY), a for or let after another its own expression, nested.
    fn xpath_40_for_let(&mut self, n: &Node) -> R {
        let flr = n.child(x::ForLetReturn).unwrap();
        let body = flr.child(x::ForExpr).or_else(|| flr.child(x::LetExpr)).or_else(|| flr.child(q::ExprSingle)).unwrap();
        let body = self.transform(body)?;
        if let Some(fc) = n.child(q::ForClause) {
            let bindings = Self::subs(fc).into_iter().map(|b| self.xpath_40_for_binding(b)).collect::<Result<Vec<_>, _>>()?;
            return Ok(form("for", vec![Sx::List(bindings), body]));
        }
        let mut bindings = Vec::new();
        for b in Self::subs(n.child(q::LetClause).unwrap()) {
            // LET-BINDING-PARTS, each (NAME VALUE TYPE) as a let clause
            for c in self.let_binding_clauses(b)? {
                let it = c.items();
                bindings.push(binding_form(it[1].clone(), it[3].clone(), it.get(5).cloned()));
            }
        }
        Ok(form("let", vec![Sx::List(bindings), body]))
    }

    /// XPATH-40-FOR-BINDING: one ForBinding (ForItemBinding |
    /// ForMemberBinding | ForEntryBinding) as the XPath IR's in-clause —
    /// PARSER:BINDING-FORM for an item, PARSER:FOR-BINDING-40 for members,
    /// keys, values or entries (XQST0089 for a key and value of one name).
    /// The PositionalVar is not read: the draft's VarName answers the XPath
    /// 3.1 REC's, which has no `$', so `for $x at $i' does not parse.
    fn xpath_40_for_binding(&mut self, b: &Node) -> R {
        let Some(inner) = b.child(q::ForItemBinding).or_else(|| b.child(q::ForMemberBinding)).or_else(|| b.child(q::ForEntryBinding)) else {
            return self.unsupported(b);
        };
        let expr = self.transform(inner.child(q::ExprSingle).unwrap())?;
        if inner.prod == q::ForItemBinding {
            let (name, ty, _) = self.name_and_type(inner.child(q::VarNameAndType).unwrap())?;
            return Ok(binding_form(name, expr, ty));
        }
        let (over, name, ty, value, value_ty) = if inner.prod == q::ForMemberBinding {
            let (name, ty, _) = self.name_and_type(inner.child(q::VarNameAndType).unwrap())?;
            ("members", name, ty, None, None)
        } else {
            let key = match inner.child(q::ForEntryKeyBinding) {
                Some(k) => Some(self.name_and_type(k.child(q::VarNameAndType).unwrap())?),
                None => None,
            };
            let value = match inner.child(q::ForEntryValueBinding) {
                Some(v) => Some(self.name_and_type(v.child(q::VarNameAndType).unwrap())?),
                None => None,
            };
            match (key, value) {
                (Some((k, kt, _)), Some((v, vt, _))) => ("entries", k, kt, Some(v), vt),
                (Some((k, kt, _)), None) => ("keys", k, kt, None, None),
                (None, Some((v, vt, _))) => ("values", v, vt, None, None),
                (None, None) => return self.unsupported(inner),
            }
        };
        if value.as_ref() == Some(&name) {
            return err::<Sx>("XQST0089", "the key and value variables of a for binding are one variable");
        }
        // (:binding V E :over OVER [:value V2] [:type T] [:value-type T2])
        let mut v = vec![name, expr, kw("over"), kw(over)];
        if let Some(val) = value {
            v.push(kw("value"));
            v.push(val);
        }
        if let Some(t) = ty {
            v.push(kw("type"));
            v.push(t);
        }
        if let Some(t) = value_ty {
            v.push(kw("value-type"));
            v.push(t);
        }
        Ok(form("binding", v))
    }

    /// QUANTIFIED-IN-CLAUSES' draft arm: a QuantifierBinding ::=
    /// VarNameAndType "in" ExprSingle as (:binding NAME EXPR [:type TYPE]).
    pub(crate) fn quantifier_binding(&mut self, c: &Node) -> Result<Sx, ReadError> {
        let (name, ty, _) = self.name_and_type(c.child(q::VarNameAndType).unwrap())?;
        let expr = self.transform(c.child(q::ExprSingle).unwrap())?;
        Ok(binding_form(name, expr, ty))
    }
}
