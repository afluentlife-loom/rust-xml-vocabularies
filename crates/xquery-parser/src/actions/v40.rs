//! XQuery 4.0's actions (cl plan-0353): the part of actions.lisp that reads
//! the draft's productions — those it ADOPTS under :4.0 (the export's
//! "adopted"), the draft-only ones they reach, and the draft alternatives
//! notes.lisp offers 3.1 productions — and the owners in src/parser
//! grammar.lisp and src/xquery/ast.lisp they build through. Every node of
//! the 4.0 table is keyed as grammar31's is ([`grammar40::p`]), so a 3.1
//! action keyed on a name reads a node of either table; what is here is
//! the reading of a shape only the draft has. A 3.1 reading never reaches
//! it: the 4.0 table is read only under 4.0 ([`crate::peg::Peg::read_40`]).

use super::super::grammar40::p as q;
use super::super::grammar40::FIRST_DRAFT_KEY;
use super::super::write::FN_URI;
use super::{err, form, kw, postfix_chain, Name, ReadError, Reader, R};
use crate::peg::{Kid, Node};
use crate::sx::Sx;
use std::rc::Rc;

type N = Rc<Node>;

/// +IMPLICIT-VARIABLE+: the variable a focus function, a mapping arrow, a
/// method call, `otherwise' and let destructuring bind — a STRING in the
/// CL IR, the name in Clark notation, as xpath-parse spells it.
pub fn implicit_variable() -> Sx {
    Sx::str("Q{urn:cl-xml-vocabularies:implicit}value")
}

fn fn_call(local: &str, args: Vec<Sx>) -> Sx {
    let mut v = vec![form("qfunc", vec![form("uri", vec![Sx::str(FN_URI)]), Sx::str(local)])];
    v.extend(args);
    let mut out = vec![kw("call")];
    out.extend(v);
    Sx::List(out)
}

/// BOOLEAN-CONSTANT-IR.
fn boolean_constant(truth: bool) -> Sx {
    fn_call(if truth { "true" } else { "false" }, vec![])
}

/// BINDING-FORM.
fn binding(var: Sx, expr: Sx) -> Sx {
    form("binding", vec![var, expr])
}

/// PARSER:OTHERWISE-FORM: (:let ((:binding Z FIRST)) (:if (fn:exists Z) Z SECOND)).
/// xpath-parse's otherwise rule builds through it too (cl plan-0366).
pub fn otherwise_form(first: Sx, second: Sx) -> Sx {
    let z = form("variable", vec![implicit_variable()]);
    form("let", vec![Sx::List(vec![binding(implicit_variable(), first)]), form("if", vec![fn_call("exists", vec![z.clone()]), z, second])])
}

/// PARSER:LET-DESTRUCTURING: the LetValueBindings a destructuring let
/// binding is defined as, in order, each (VARIABLE, EXPR, TYPE) — the
/// draft's own expansion, $temp (+IMPLICIT-VARIABLE+) first, carrying the
/// declared type (`array(*)' / `map(*)' assumed for an array or a map
/// binding), then each variable from fn:items-at / fn:subsequence, array:get
/// or a lookup by its local part. KIND is "sequence", "array" or "map";
/// VARS each (name, declared type, local part). The one owner of the
/// expansion: the XQuery reader's LetBinding and xpath-parse's let binding
/// (cl plan-0366) both build through it.
pub fn let_destructuring(kind: &str, vars: Vec<(Sx, Option<Sx>, String)>, declared: Option<Sx>, expr: Sx) -> Vec<(Sx, Sx, Option<Sx>)> {
    let temp = form("variable", vec![implicit_variable()]);
    let temp_type = match (declared, kind) {
        (Some(t), "sequence") => Some(t),
        (Some(t), _) => Some(form("seq-type", vec![t.items().get(1).cloned().unwrap_or(Sx::Nil)])),
        (None, "sequence") => None,
        (None, "array") => Some(form("seq-type", vec![form("array-test", vec![])])),
        (None, _) => Some(form("seq-type", vec![form("map-test", vec![])])),
    };
    let mut out = vec![(implicit_variable(), expr, temp_type)];
    let count = vars.len();
    for (i, (name, ty, local)) in vars.into_iter().enumerate() {
        let index = form("number", vec![Sx::Int((i + 1).to_string())]);
        let value = match kind {
            "sequence" if i + 1 < count => fn_call("items-at", vec![temp.clone(), index]),
            "sequence" => fn_call("subsequence", vec![temp.clone(), form("number", vec![Sx::Int(count.to_string())])]),
            "array" => form("call", vec![form("qfunc", vec![form("uri", vec![Sx::str("http://www.w3.org/2005/xpath-functions/array")]), Sx::str("get")]), temp.clone(), index]),
            _ => postfix_chain(temp.clone(), vec![form("lookup-op", vec![Sx::Str(local)])]),
        };
        out.push((name, value, ty));
    }
    out
}

/// PARSER:NUMERIC-LITERAL-DIGITS: the digits with the underscores 4.0
/// allows between them taken out.
fn numeric_digits(text: &str) -> String {
    text.chars().filter(|c| *c != '_').collect()
}

/// The decimal digits of the integer TEXT spells in RADIX (16 or 2), no
/// leading zeros: PARSER:RADIX-INTEGER-LITERAL-VALUE, arbitrary precision.
fn radix_value(text: &str, radix: u32) -> String {
    // base 10^9 limbs, least significant first
    let mut limbs: Vec<u64> = vec![0];
    for c in text.chars().filter(|c| *c != '_') {
        let mut carry = c.to_digit(radix).expect("a digit of the radix") as u64;
        for l in limbs.iter_mut() {
            let x = *l * radix as u64 + carry;
            *l = x % 1_000_000_000;
            carry = x / 1_000_000_000;
        }
        while carry > 0 {
            limbs.push(carry % 1_000_000_000);
            carry /= 1_000_000_000;
        }
    }
    let mut s = limbs.last().unwrap().to_string();
    for l in limbs.iter().rev().skip(1) {
        s.push_str(&format!("{l:09}"));
    }
    s
}

/// PARSER:ATOMIC-LITERAL-IR-P.
fn atomic_literal(ir: &Sx) -> Option<&'static str> {
    match ir.head() {
        Some("literal") => Some("string"),
        Some("qname-literal") => Some("QName"),
        Some("number") => Some("numeric"),
        Some("neg" | "pos") if ir.items().get(1).and_then(Sx::head) == Some("number") => Some("numeric"),
        _ => None,
    }
}

/// PARSER:GENERALIZED-ATOMIC-TYPE-FORM-P.
fn generalized_atomic(t: &Sx) -> bool {
    match t.head() {
        Some("atomic-type" | "enum-type") => true,
        Some("choice-type") => t.items()[1..].iter().all(generalized_atomic),
        _ => false,
    }
}

/// PARSER:CHOICE-ITEM-TYPE.
fn choice_item_type(mut alternatives: Vec<Sx>) -> Sx {
    if alternatives.len() > 1 {
        let mut v = vec![kw("choice-type")];
        v.extend(alternatives);
        Sx::List(v)
    } else {
        alternatives.pop().unwrap_or(Sx::Nil)
    }
}

/// PARSER:TYPED-MAP-TYPE (no item-type syntax: a key that is a type name
/// stands).
fn typed_map_type(key: Sx, value: Sx) -> R {
    if key.head() != Some("atomic-type") && !generalized_atomic(&key) {
        return err("XPST0152", format!("the key type of a map type must be a generalized atomic type, not {}", key.head().unwrap_or("?")));
    }
    Ok(form("map-test", vec![key, value]))
}

/// PARSER:KIND-TEST-NAME over a NameTestUnion's tests.
fn kind_test_name(mut tests: Vec<Sx>) -> Sx {
    if tests.len() == 1 {
        tests.pop().unwrap()
    } else {
        let mut v = vec![kw("name-union")];
        v.extend(tests);
        Sx::List(v)
    }
}

impl Reader<'_> {
    /// The draft-only productions' actions (DEFINE-ACTION-40), then the
    /// pass-through rule.
    pub(crate) fn transform_40(&mut self, n: &Node) -> R {
        let pr = n.prod;
        if Self::xpath_only(n) {
            return self.transform_xpath40(n);
        }
        if pr == q::OtherwiseExpr {
            let mut it = Self::subs(n).into_iter();
            let mut acc = self.transform(it.next().unwrap())?;
            for x in it {
                acc = otherwise_form(acc, self.transform(x)?);
            }
            return Ok(acc);
        }
        if pr == q::ButWithExpr {
            let mut it = Self::subs(n).into_iter();
            let mut acc = self.transform(it.next().unwrap())?;
            for x in it {
                acc = form("but-with", vec![acc, self.transform(x)?]);
            }
            return Ok(acc);
        }
        if pr == q::CoerceExpr {
            let operand = self.transform(Self::subs(n)[0])?;
            return Ok(match n.child(q::SequenceType) {
                Some(st) => form("coerce", vec![operand, self.transform(st)?]),
                None => operand,
            });
        }
        if pr == q::ContextValueRef {
            return Ok(form("context-item", vec![]));
        }
        if pr == q::HexIntegerLiteral || pr == q::BinaryIntegerLiteral {
            let t = self.op_text(n);
            return Ok(form("number", vec![Sx::Int(radix_value(&t[2..], if pr == q::HexIntegerLiteral { 16 } else { 2 }))]));
        }
        if pr == q::QNameLiteral {
            return self.qname_literal(n);
        }
        if pr == q::StringTemplate {
            return self.string_template(n);
        }
        if pr == q::PipelineExpr {
            let mut it = Self::subs(n).into_iter();
            let mut acc = self.transform(it.next().unwrap())?;
            for x in it {
                acc = form("pipeline", vec![acc, self.transform(x)?]);
            }
            return Ok(acc);
        }
        if pr == q::ElementNodeType {
            return self.element_test(n);
        }
        if pr == q::SchemaElementNodeType {
            return Ok(form("kind-test", vec![kw("schema-element"), self.kind_test_name(n.child(q::ElementName).unwrap())?]));
        }
        if pr == q::AnyRecordType {
            return Ok(form("record-type", vec![kw("wildcard")]));
        }
        if pr == q::TypedRecordType {
            return self.record_type(n);
        }
        if pr == q::JNodeType {
            return self.jnode_type(n);
        }
        if pr == q::AnyXNodeType {
            return Ok(form("kind-test", vec![kw("xnode")]));
        }
        let subs = Self::subs(n);
        if subs.len() == 1 && !n.kids.iter().any(|k| matches!(k, Kid::T(..))) {
            return self.transform(subs[0]);
        }
        self.unsupported(n)
    }

    /// Is N's production one only the draft defines?
    pub(crate) fn draft_only(n: &Node) -> bool {
        n.prod >= FIRST_DRAFT_KEY
    }

    // ---------------------------------------------------------------
    // literals and names

    /// INTEGER-LITERAL-VALUE: its digits, the 4.0 underscores out.
    pub(crate) fn integer_digits(&self, n: &Node) -> String {
        numeric_digits(&self.op_text(n))
    }

    /// QNAME-LITERAL-EQNAME: NAME, the child of the `#'-marked node N, with
    /// nothing between `#' and it (spec:xquery-40#id-qname-literals “QName
    /// Literals”: `No whitespace or comment is permitted between the #
    /// character and the EQName').
    pub(crate) fn marked_name<'n>(&self, n: &'n Node, name: u16) -> Result<&'n N, ReadError> {
        let child = n.child(name).unwrap();
        let hash = (n.start..n.end).find(|i| self.src[*i] == '#').unwrap_or(n.start);
        let text = self.op_text(child);
        let at: String = self.src[hash + 1..(hash + 1 + text.chars().count()).min(self.src.len())].iter().collect();
        if at != text {
            return err("XPST0003", format!("syntax error at {}: a name directly after `#' (a QName literal holds no whitespace or comment)", hash + 1));
        }
        Ok(child)
    }

    /// QNameLiteral ::= "#" EQName, PARSER:QNAME-LITERAL's shape.
    fn qname_literal(&self, n: &Node) -> R {
        let e = self.marked_name(n, q::EQName)?;
        let prefix = self.uri_qualified_prefix(e)?;
        Ok(match self.eqname_parts(e)? {
            Name::Local(l) => form("qname-literal", vec![Sx::Nil, Sx::Str(l)]),
            Name::Prefix(p, l) => form("qname-literal", vec![Sx::Str(p), Sx::Str(l)]),
            Name::Uri(u, l) if u.is_empty() && prefix.is_none() => form("qname-literal", vec![Sx::Nil, Sx::Str(l)]),
            Name::Uri(u, l) => {
                let mut q = vec![kw("uri"), Sx::Str(u)];
                if let Some(p) = prefix {
                    q.push(Sx::Str(p));
                }
                form("qname-literal", vec![Sx::List(q), Sx::Str(l)])
            }
        })
    }

    /// PARSER:URI-QUALIFIED-NAME-PREFIX: the prefix a 4.0 URIQualifiedName
    /// writes after its braced URI, XPST0154 after `Q{}'.
    pub(crate) fn uri_qualified_prefix(&self, n: &Node) -> Result<Option<String>, ReadError> {
        let e = self.eqname_node(n)?;
        let Some(u) = e.child(q::URIQualifiedName) else { return Ok(None) };
        let names = u.children(q::NCName);
        if names.len() < 2 {
            return Ok(None);
        }
        let prefix = self.op_text(names[0]);
        if self.braced_uri_value(u.child(q::BracedURILiteral).unwrap())?.is_empty() {
            return err("XPST0154", format!("the URIQualifiedName Q{{}}{prefix}:… has a prefix and no namespace URI"));
        }
        Ok(Some(prefix))
    }

    /// STRING-TEMPLATE-PARTS through STRING-CONSTRUCTOR-EXPRESSION.
    fn string_template(&mut self, n: &Node) -> R {
        let mut parts = Vec::new();
        for part in Self::subs(n) {
            if part.prod == q::StringTemplateFixedPart {
                let raw: Vec<char> = self.src[part.start..part.end].to_vec();
                let mut s = String::new();
                let mut i = 0;
                while i < raw.len() {
                    let c = raw[i];
                    s.push(c);
                    i += if "{}`".contains(c) && i + 1 < raw.len() && raw[i + 1] == c { 2 } else { 1 };
                }
                parts.push(Some(Sx::Str(s)));
            } else {
                let e = part.child(q::EnclosedExpr).and_then(|x| x.child(q::Expr));
                parts.push(match e {
                    Some(e) => Some(self.transform(e)?),
                    None => None,
                });
            }
        }
        Ok(super::string_parts_expression(parts))
    }

    // ---------------------------------------------------------------
    // calls

    /// ARGUMENT-LIST-IR over either grammar's ArgumentList: the positional
    /// arguments, then each KeywordArgument (PARSER:KEYWORD-ARGUMENT); a
    /// keyword argument where the call does not name its function (STATIC
    /// false) is XPST0003 (REFUSE-KEYWORD-ARGUMENTS).
    pub(crate) fn argument_list_ir(&mut self, al: &Node, static_call: bool) -> Result<Vec<Sx>, ReadError> {
        let positional = al.child(q::PositionalArguments);
        let keywords = al.child(q::KeywordArguments);
        if let (Some(k), false) = (keywords, static_call) {
            return err("XPST0003", format!("syntax error at {}: expecting a positional argument (a dynamic function call takes no keyword arguments)", k.start));
        }
        let mut out = Vec::new();
        let args: Vec<&N> = match (positional, keywords) {
            (Some(p), _) => Self::subs(p),
            (None, Some(_)) => Vec::new(),
            (None, None) => Self::subs(al),
        };
        for a in args {
            out.push(self.transform(a)?);
        }
        if let Some(ks) = keywords {
            for k in ks.children(q::KeywordArgument) {
                let name = match self.eqname_parts(k.child(q::EQName).unwrap())? {
                    Name::Local(l) => l,
                    Name::Prefix(p, l) => format!("{p}:{l}"),
                    Name::Uri(u, l) => format!("Q{{{u}}}{l}"),
                };
                out.push(form("keyword-argument", vec![Sx::Str(name), self.transform(k.child(q::Argument).unwrap())?]));
            }
        }
        Ok(out)
    }

    /// ARROW-TARGET-APPLICATION: one arrow of the draft's ArrowExpr,
    /// SequenceArrowTarget (`=>') or MappingArrowTarget (`=!>', over
    /// `for $u in U': PARSER:MAPPING-ARROW).
    pub(crate) fn arrow_target(&mut self, target: &Node, subject: Sx) -> R {
        let at = target.child(q::ArrowTarget).unwrap();
        let mapping = target.prod == q::MappingArrowTarget;
        let subject_here = if mapping { form("variable", vec![implicit_variable()]) } else { subject.clone() };
        let call = if let Some(c) = at.child(q::FunctionCall) {
            let name = self.function_name(c.child(q::EQName).unwrap())?;
            let args = self.argument_list_ir(c.child(q::ArgumentList).unwrap(), true)?;
            let mut v = vec![kw("call"), name, subject_here];
            v.extend(args);
            Sx::List(v)
        } else {
            let d = at.child(q::RestrictedDynamicCall).unwrap();
            let parts = Self::subs(d);
            let callee = self.transform(parts[0])?;
            let mut v = vec![kw("dynamic-call"), subject_here];
            if let Some(pa) = parts[1].child(q::PositionalArguments) {
                for a in Self::subs(pa) {
                    v.push(self.transform(a)?);
                }
            }
            postfix_chain(callee, vec![Sx::List(v)])
        };
        Ok(if mapping { form("for", vec![Sx::List(vec![binding(implicit_variable(), subject)]), call]) } else { call })
    }

    /// The postfixes of [121] PostfixExpr under 4.0, a method call's NCName
    /// and PositionalArgumentList among them: PARSER:POSTFIX-EXPRESSION.
    pub(crate) fn postfix_40(&mut self, base: Sx, parts: &[&N]) -> R {
        let mut base = base;
        let mut pending = Vec::new();
        let mut i = 0;
        while i < parts.len() {
            let p = parts[i];
            if p.prod == q::NCName {
                let name = self.op_text(p);
                let mut args = Vec::new();
                if let Some(pa) = parts.get(i + 1).and_then(|l| l.child(q::PositionalArguments)) {
                    for a in Self::subs(pa) {
                        args.push(self.transform(a)?);
                    }
                }
                i += 2;
                if args.iter().any(|a| a.head() == Some("placeholder")) {
                    return err("XPST0003", format!("a method call =?> {name}(…) must not be a partial function application"));
                }
                let subject = if pending.is_empty() { base } else { postfix_chain(base, std::mem::take(&mut pending)) };
                let z = form("variable", vec![implicit_variable()]);
                let mut call = vec![kw("dynamic-call"), z.clone()];
                call.extend(args);
                base = form(
                    "for",
                    vec![
                        Sx::List(vec![form("binding", vec![implicit_variable(), subject, kw("type"), form("seq-type", vec![form("map-test", vec![])])])]),
                        postfix_chain(z, vec![form("lookup-op", vec![Sx::Str(name)]), Sx::List(call)]),
                    ],
                );
                continue;
            }
            pending.push(self.postfix_step(p)?);
            i += 1;
        }
        Ok(if pending.is_empty() { base } else { postfix_chain(base, pending) })
    }

    // ---------------------------------------------------------------
    // functions

    /// INLINE-FUNCTION-SIGNATURE: (params node, return type node, focus?).
    pub(crate) fn inline_signature<'n>(&self, n: &'n Node) -> (Option<&'n N>, Option<&'n N>, bool) {
        if let Some(sig) = n.child(q::FunctionSignature) {
            let rt = sig.child(q::TypeDeclaration).and_then(|t| t.child(q::SequenceType));
            (sig.child(q::ParamList), rt, false)
        } else if self.has_token(n, "(") {
            (n.child(q::ParamList), n.child(q::SequenceType), false)
        } else {
            (None, None, true)
        }
    }

    /// PARSER:FOCUS-FUNCTION.
    pub(crate) fn focus_function(body: Sx, annotations: Vec<Sx>) -> Sx {
        let z = implicit_variable();
        let mut v = vec![
            kw("inline-fn"),
            Sx::List(vec![form("fn-param", vec![z.clone(), Sx::Nil])]),
            Sx::Nil,
            form("pipeline", vec![form("variable", vec![z]), body]),
        ];
        if !annotations.is_empty() {
            v.push(kw("annotations"));
            v.push(Sx::List(annotations));
        }
        Sx::List(v)
    }

    /// ANNOTATION-IR's constants: a Literal's own IR, `-' N the :neg of it,
    /// `true()' / `false()' the built-in functions by URI.
    pub(crate) fn annotation_values(&mut self, a: &Node) -> Result<Vec<Sx>, ReadError> {
        let constants = a.children(q::Constant);
        if constants.is_empty() {
            return a.children(q::Literal).into_iter().map(|l| self.transform(l)).collect();
        }
        let mut out = Vec::new();
        for c in constants {
            let inner = Self::subs(c).into_iter().next();
            let written = self.tokens(c);
            out.push(match inner {
                None => boolean_constant(written.iter().any(|t| t == "true")),
                Some(i) if written.iter().any(|t| t == "-") => form("neg", vec![self.transform(i)?]),
                Some(i) => self.transform(i)?,
            });
        }
        Ok(out)
    }

    // ---------------------------------------------------------------
    // control

    /// CONDITIONAL-BRANCHES: `if (C) { A }' is `if (C) then A else ()'.
    pub(crate) fn conditional_branches(&mut self, n: &Node) -> Result<(Sx, Sx), ReadError> {
        if let Some(b) = n.child(q::BracedAction) {
            return Ok((self.transform(b.child(q::EnclosedExpr).unwrap())?, form("sequence", vec![])));
        }
        let host: &Node = n.child(q::UnbracedActions).map(|u| &**u).unwrap_or(n);
        let es = host.children(q::ExprSingle);
        Ok((self.transform(es[0])?, self.transform(es[1])?))
    }

    /// SWITCH-EXPRESSION-IR over either grammar's tree; an absent
    /// comparand is `true()' (SWITCH-ABSENT-COMPARAND).
    pub(crate) fn switch_expression(&mut self, n: &Node) -> R {
        let comparand = n.child(q::SwitchComparand);
        let braced = n.child(q::BracedSwitchCases);
        let cases: &Node = n.child(q::SwitchCases).or_else(|| braced.and_then(|b| b.child(q::SwitchCases))).map(|c| &**c).unwrap_or(n);
        let operand_host: &Node = comparand.map(|c| &**c).unwrap_or(n);
        let operand = match operand_host.child(q::Expr) {
            Some(e) => self.transform(e)?,
            None => boolean_constant(true),
        };
        let mut v = vec![kw("switch"), operand];
        for c in cases.children(q::SwitchCaseClause) {
            v.push(self.transform(c)?);
        }
        v.push(form("default", vec![self.transform(cases.child(q::ExprSingle).unwrap())?]));
        Ok(Sx::List(v))
    }

    // ---------------------------------------------------------------
    // FLWOR

    /// LET-BINDING-CLAUSES over either grammar's LetBinding.
    pub(crate) fn let_binding_clauses(&mut self, b: &Node) -> Result<Vec<Sx>, ReadError> {
        let clause = |name: Sx, value: Sx, ty: Option<Sx>| {
            let mut v = vec![kw("let"), name, kw("="), value];
            if let Some(t) = ty {
                v.push(kw("type"));
                v.push(t);
            }
            Sx::List(v)
        };
        let inner = b.child(q::LetValueBinding).or_else(|| b.child(q::LetSequenceBinding)).or_else(|| b.child(q::LetArrayBinding)).or_else(|| b.child(q::LetMapBinding));
        let Some(inner) = inner else {
            let name = self.var_symbol(b.child(q::VarName).unwrap())?;
            let value = self.transform(b.child(q::ExprSingle).unwrap())?;
            let ty = match b.child(q::TypeDeclaration) {
                Some(t) => Some(self.transform(t)?),
                None => None,
            };
            return Ok(vec![clause(name, value, ty)]);
        };
        if inner.prod == q::LetValueBinding {
            let (name, ty, _) = self.name_and_type(inner.child(q::VarNameAndType).unwrap())?;
            let value = self.transform(inner.child(q::ExprSingle).unwrap())?;
            return Ok(vec![clause(name, value, ty)]);
        }
        let kind = if inner.prod == q::LetSequenceBinding {
            "sequence"
        } else if inner.prod == q::LetArrayBinding {
            "array"
        } else {
            "map"
        };
        let vars = inner.children(q::VarNameAndType).into_iter().map(|v| self.name_and_type(v)).collect::<Result<Vec<_>, _>>()?;
        let declared = match inner.child(q::TypeDeclaration) {
            Some(t) => Some(self.transform(t)?),
            None => None,
        };
        let expr = self.transform(inner.child(q::ExprSingle).unwrap())?;
        Ok(let_destructuring(kind, vars, declared, expr).into_iter().map(|(name, value, ty)| clause(name, value, ty)).collect())
    }

    /// A VarNameAndType ::= "$" EQName TypeDeclaration?: (name, type, local).
    pub(crate) fn name_and_type(&mut self, v: &Node) -> Result<(Sx, Option<Sx>, String), ReadError> {
        let e = v.child(q::EQName).unwrap();
        let name = self.var_symbol(e)?;
        let ty = match v.child(q::TypeDeclaration) {
            Some(t) => Some(self.transform(t)?),
            None => None,
        };
        let local = match self.eqname_parts(e)? {
            Name::Local(l) | Name::Prefix(_, l) | Name::Uri(_, l) => l,
        };
        Ok((name, ty, local))
    }

    /// FOR-BINDING's draft arms: ForMemberBinding and ForEntryBinding,
    /// through FOR-CLAUSE's :over.
    pub(crate) fn for_binding_40(&mut self, b: &Node) -> Result<Option<Sx>, ReadError> {
        let key = b.child(q::ForEntryKeyBinding);
        let value = b.child(q::ForEntryValueBinding);
        let member = if key.is_none() && value.is_none() { b.child(q::VarNameAndType) } else { None };
        if key.is_none() && value.is_none() && member.is_none() {
            return Ok(None);
        }
        let at = match b.child(q::PositionalVar) {
            Some(a) => Some(self.var_symbol(a.child(q::VarName).unwrap())?),
            None => None,
        };
        let expr = self.transform(b.child(q::ExprSingle).unwrap())?;
        let (var, ty, over, val, val_ty) = if let Some(m) = member {
            let (n, t, _) = self.name_and_type(m)?;
            (n, t, "members", None, None)
        } else {
            let k = match key {
                Some(k) => Some(self.name_and_type(k.child(q::VarNameAndType).unwrap())?),
                None => None,
            };
            let v = match value {
                Some(v) => Some(self.name_and_type(v.child(q::VarNameAndType).unwrap())?),
                None => None,
            };
            match (k, v) {
                (Some((kn, kt, _)), Some((vn, vt, _))) => (kn, kt, "entries", Some(vn), vt),
                (Some((kn, kt, _)), None) => (kn, kt, "keys", None, None),
                (None, Some((vn, vt, _))) => (vn, vt, "values", None, None),
                (None, None) => unreachable!(),
            }
        };
        if let Some(v) = &val {
            if *v == var {
                return err("XQST0089", "the key and value variables of a for binding are one variable");
            }
        }
        for x in std::iter::once(&var).chain(val.iter()) {
            if at.as_ref() == Some(x) {
                return err("XQST0089", "the positional variable has the name of the variable it is associated with");
            }
        }
        let mut v = vec![kw("for"), var, kw("in"), expr, kw("over"), kw(over)];
        if let Some(x) = val {
            v.push(kw("value"));
            v.push(x);
        }
        if let Some(a) = at {
            v.push(kw("at"));
            v.push(a);
        }
        if let Some(t) = ty {
            v.push(kw("type"));
            v.push(t);
        }
        if let Some(t) = val_ty {
            v.push(kw("value-type"));
            v.push(t);
        }
        Ok(Some(Sx::List(v)))
    }

    /// WINDOW-CONDITION-DEFAULT: `when' omitted is `when true()'.
    pub(crate) fn window_condition_default() -> Sx {
        boolean_constant(true)
    }

    // ---------------------------------------------------------------
    // types

    /// CAST-TARGET-IR through PARSER:CAST-TARGET.
    pub(crate) fn cast_target(&mut self, target: &Node) -> R {
        let type_name = target.child(q::TypeName);
        let t = if let Some(tn) = type_name {
            self.atomic_type(tn)?
        } else if let Some(c) = target.child(q::ChoiceItemType) {
            let alts = c.children(q::ItemType).into_iter().map(|i| self.transform(i)).collect::<Result<Vec<_>, _>>()?;
            choice_item_type(alts)
        } else if let Some(e) = target.child(q::EnumerationType) {
            self.enumeration(e)?
        } else if let Some(a) = target.child(q::ArrayType) {
            match a.child(q::TypedArrayType) {
                Some(t) => form("array-test", vec![self.transform(t.child(q::SequenceType).unwrap())?]),
                None => form("array-test", vec![]),
            }
        } else if let Some(m) = target.child(q::MapType) {
            match m.child(q::TypedMapType) {
                Some(t) => {
                    let k = self.transform(t.child(q::ItemType).unwrap())?;
                    let v = self.transform(t.child(q::SequenceType).unwrap())?;
                    typed_map_type(k, v)?
                }
                None => form("map-test", vec![]),
            }
        } else {
            self.transform(target.child(q::RecordType).unwrap())?
        };
        let item_type_syntax = type_name.is_none();
        if !(t.head() == Some("atomic-type") && !item_type_syntax) && !(generalized_atomic(&t) || matches!(t.head(), Some("array-test" | "map-test" | "record-type" | "record-ref"))) {
            return err("XPST0080", format!("{} is not a permitted target type for cast or castable", t.head().unwrap_or("?")));
        }
        Ok(if self.has_token(target, "?") { form("single-type", vec![t, kw("optional")]) } else { form("single-type", vec![t]) })
    }

    /// PARSER:ENUMERATION-TYPE over the StringLiterals of N.
    pub(crate) fn enumeration(&mut self, n: &Node) -> R {
        let mut v = vec![kw("enum-type")];
        for l in n.children(q::StringLiteral) {
            v.push(Sx::Str(self.string_literal_value(&self.op_text(l))?));
        }
        Ok(Sx::List(v))
    }

    /// NAME-TEST-UNION-IR: a NameTestUnion's tests, each as a step's.
    pub(crate) fn name_test_union(&mut self, n: &Node) -> Result<Vec<Sx>, ReadError> {
        let mut out = Vec::new();
        for t in n.children(q::NameTest) {
            out.push(match t.child(q::Wildcard) {
                Some(w) => self.wildcard(w)?,
                None => self.kind_test_name(t.child(q::EQName).unwrap())?,
            });
        }
        Ok(out)
    }

    /// ELEMENT-TEST-IR over [199] ElementTest or the draft's ElementNodeType.
    pub(crate) fn element_test(&mut self, n: &Node) -> R {
        let mut v = vec![kw("kind-test"), kw("element")];
        if let Some(nm) = n.child(q::ElementNameOrWildcard) {
            v.push(self.name_or_wildcard(nm)?);
        } else if let Some(u) = n.child(q::NameTestUnion) {
            let tests = self.name_test_union(u)?;
            v.push(kind_test_name(tests));
        }
        if let Some(t) = n.child(q::TypeName) {
            v.push(self.kind_test_name(t)?);
            if self.has_token(n, "?") {
                v.push(kw("nillable"));
            }
        }
        Ok(Sx::List(v))
    }

    /// [195] AttributeTest, or the draft's AttributeNodeType.
    pub(crate) fn attribute_test(&mut self, n: &Node) -> R {
        let mut v = vec![kw("kind-test"), kw("attribute")];
        if let Some(nm) = n.child(q::AttribNameOrWildcard) {
            v.push(self.name_or_wildcard(nm)?);
        } else if let Some(u) = n.child(q::NameTestUnion) {
            let tests = self.name_test_union(u)?;
            v.push(kind_test_name(tests));
        }
        if let Some(t) = n.child(q::TypeName) {
            v.push(self.kind_test_name(t)?);
        }
        Ok(Sx::List(v))
    }

    /// [190] DocumentTest, or the draft's DocumentNodeType: a NameTestUnion
    /// argument is PARSER:DOCUMENT-NODE-NAME-TEST's abbreviation.
    pub(crate) fn document_test(&mut self, n: &Node) -> R {
        Ok(match Self::subs(n).first() {
            None => form("kind-test", vec![kw("document-node")]),
            Some(inner) if inner.prod == q::NameTestUnion => {
                let tests = self.name_test_union(inner)?;
                form("kind-test", vec![kw("document-node"), form("kind-test", vec![kw("element"), kind_test_name(tests)])])
            }
            Some(inner) => form("kind-test", vec![kw("document-node"), self.transform(inner)?]),
        })
    }

    /// [209] TypedFunctionTest, or the draft's TypedFunctionType whose
    /// parameters may be named (PARSER:TYPED-FUNCTION-TYPE: the names do
    /// not reach the IR; one written twice is XQST0039).
    pub(crate) fn typed_function_test(&mut self, n: &Node) -> R {
        let named = n.children(q::TypedFunctionParam);
        let mut types = n.children(q::SequenceType).into_iter().map(|c| self.transform(c)).collect::<Result<Vec<_>, _>>()?;
        let ret = types.pop().unwrap();
        if named.is_empty() {
            return Ok(form("function-test", vec![Sx::list(types), ret]));
        }
        let mut names: Vec<Sx> = Vec::new();
        let mut params = Vec::new();
        for p in named {
            if let Some(e) = p.child(q::EQName) {
                let name = self.var_symbol(e)?;
                if names.contains(&name) {
                    return err("XQST0039", "a parameter name is written twice in a function type");
                }
                names.push(name);
            }
            params.push(self.transform(p.child(q::SequenceType).unwrap())?);
        }
        Ok(form("function-test", vec![Sx::list(params), ret]))
    }

    /// [212] TypedMapTest, or the draft's TypedMapType keyed by an ItemType.
    pub(crate) fn typed_map_test(&mut self, n: &Node) -> R {
        let key = match n.child(q::AtomicOrUnionType) {
            Some(a) => self.transform(a)?,
            None => self.transform(n.child(q::ItemType).unwrap())?,
        };
        let value = self.transform(n.child(q::SequenceType).unwrap())?;
        typed_map_type(key, value)
    }

    /// RECORD-FIELD-DECLARATIONS through PARSER:RECORD-TYPE.
    fn record_type(&mut self, n: &Node) -> R {
        let mut v = vec![kw("record-type")];
        let mut seen: Vec<String> = Vec::new();
        for field in n.children(q::FieldDecl) {
            let name_node = field.child(q::FieldName).unwrap();
            let name = match name_node.child(q::NCName) {
                Some(nc) => self.op_text(nc),
                None => self.string_literal_value(&self.op_text(name_node.child(q::StringLiteral).unwrap()))?,
            };
            if seen.contains(&name) {
                return err("XPST0021", format!("the field name {name:?} is declared twice in a record type"));
            }
            seen.push(name.clone());
            let ty = match field.child(q::SequenceType) {
                Some(t) => self.transform(t)?,
                None => form("seq-type", vec![form("kind-test", vec![kw("item")]), kw("*")]),
            };
            v.push(Sx::List(vec![Sx::Str(name), ty]));
        }
        Ok(Sx::List(v))
    }

    /// JNODE-TYPE-IR.
    fn jnode_type(&mut self, n: &Node) -> R {
        let key = if n.child(q::JRootSelector).is_some() {
            kw("root")
        } else if let Some(nc) = n.child(q::NCName) {
            form("key", vec![Sx::Str(self.op_text(nc))])
        } else if let Some(c) = n.child(q::Constant) {
            self.jnode_constant_key(c)?
        } else {
            kw("*")
        };
        let ty = match n.child(q::SequenceType) {
            Some(t) => self.transform(t)?,
            None => Sx::Nil,
        };
        Ok(form("jnode-type", vec![key, ty]))
    }

    /// JNODE-CONSTANT-KEY through PARSER:JNODE-TYPE-KEY.
    fn jnode_constant_key(&mut self, c: &Node) -> R {
        let literal = c.child(q::StringLiteral).or_else(|| c.child(q::NumericLiteral)).or_else(|| c.child(q::QNameLiteral));
        let text = self.text(c);
        let text = text.trim_start_matches(super::is_xml_space);
        let Some(l) = literal else {
            // XPATH-TRUE / XPATH-FALSE, which the IR writes by name
            return Ok(form("key", vec![kw(if text.starts_with("true") { "true" } else { "false" })]));
        };
        let ir = self.transform(l)?;
        let value = match ir.head() {
            Some("literal") => ir.items()[1].clone(),
            Some("number") => ir.items()[1].clone(),
            _ => return err("XPST0003", "a QName literal as the key of a JNode type is not supported yet"),
        };
        let value = if text.starts_with('-') {
            match value {
                Sx::Int(i) => Sx::Int(if i == "0" { i } else { format!("-{i}") }),
                Sx::Dec(d, scale) => Sx::Dec(format!("-{d}"), scale),
                Sx::Dbl(d) => Sx::Dbl(-d),
                other => other,
            }
        } else {
            value
        };
        Ok(form("key", vec![value]))
    }

    // ---------------------------------------------------------------
    // constructors

    /// MAP-CONSTRUCTOR-ENTRY-IR over either grammar's entry; a keyless one
    /// is (:entries . E) (PARSER:KEYLESS-MAP-ENTRY, XPTY0004 for a literal).
    pub(crate) fn map_entry(&mut self, e: &Node) -> R {
        if let Some(k) = e.child(q::MapKeyExpr) {
            return Ok(Sx::pair(self.transform(k)?, self.transform(e.child(q::MapValueExpr).unwrap())?));
        }
        let es = e.children(q::ExprSingle);
        if es.len() == 2 {
            return Ok(Sx::pair(self.transform(es[0])?, self.transform(es[1])?));
        }
        let x = self.transform(es[0])?;
        if let Some(what) = atomic_literal(&x) {
            return err("XPTY0004", format!("a map constructor entry with no key must deliver maps, and a {what} literal never does"));
        }
        Ok(Sx::pair(kw("entries"), x))
    }

    /// COMPUTED-NODE-NAME-NODES: (name node, expression node) of a computed
    /// constructor whose name the draft wraps in WRAPPER.
    pub(crate) fn computed_name_nodes<'n>(&self, n: &'n Node, wrapper: u16, marked: u16, plain: u16, name: u16) -> Result<Option<(Option<&'n N>, Option<&'n N>)>, ReadError> {
        let Some(w) = n.child(wrapper) else { return Ok(None) };
        let name_node = if let Some(m) = w.child(marked) {
            Some(self.marked_name(m, name)?)
        } else {
            w.child(plain).and_then(|p| p.child(name))
        };
        Ok(Some((name_node, w.child(q::Expr))))
    }

    /// FINALLY-CLAUSE.
    pub(crate) fn finally_clause(&mut self, n: &Node) -> Result<Option<Sx>, ReadError> {
        match n.child(q::FinallyClause) {
            Some(f) => Ok(Some(form("finally", vec![self.transform(f.child(q::EnclosedExpr).unwrap())?]))),
            None => Ok(None),
        }
    }

    /// The draft's NodeTest arms (NODE-TEST): a UnionNodeTest's members,
    /// a DynamicNodeTest's expression.
    pub(crate) fn node_test_40(&mut self, t: &Node) -> Result<Option<Sx>, ReadError> {
        let members = t.children(q::NodeTest);
        if !members.is_empty() {
            let mut v = vec![kw("union-test")];
            for m in members {
                v.push(self.node_test(m)?);
            }
            return Ok(Some(Sx::List(v)));
        }
        if let Some(e) = t.child(q::EnclosedExpr) {
            let x = self.transform(e)?;
            return Ok(Some(form("dynamic-node-test", vec![if x.is_nil() { form("sequence", vec![]) } else { x }])));
        }
        if let Some(k) = t.child(q::JNodeType).or_else(|| t.child(q::AnyXNodeType)) {
            return Ok(Some(self.transform(k)?));
        }
        Ok(None)
    }

    /// LOOKUP-LITERAL-KEY over a draft KeySpecifier's Literal, VarRef or
    /// ContextValueRef.
    pub(crate) fn lookup_literal_key(&mut self, k: &Node) -> Result<Option<Sx>, ReadError> {
        let Some(e) = k.child(q::Literal).or_else(|| k.child(q::VarRef)).or_else(|| k.child(q::ContextValueRef)) else { return Ok(None) };
        let ir = self.transform(e)?;
        Ok(Some(match ir.head() {
            Some("literal") => ir.items()[1].clone(),
            Some("number") if matches!(ir.items()[1], Sx::Int(_)) => ir.items()[1].clone(),
            _ => form("paren", vec![ir]),
        }))
    }
}
