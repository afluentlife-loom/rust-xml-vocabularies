//! Parse tree to IR: a port of the CL reader's src/xquery/actions.lisp
//! (XQuery 3.1's part) and of the owners it builds through (src/xquery
//! ast.lisp, src/parser grammar.lisp). ONE PRODUCTION AT A TIME, keyed by
//! production; a production with one sub-production and no terminal of its
//! own passes through (the PASS-THROUGH RULE); anything else without an
//! action is refused by name, never guessed at.
//!
//! The IR is the CL engine's, so [`write`](super::write) writes it as the
//! export does and the export is the oracle. Where a CL owner raises a
//! static error while the query is read, the same code is raised here
//! ([`ReadError`]); where this port does not yet raise one the CL reader
//! raises, the parity run classifies the row.

use super::grammar31::p;
use super::notes::{is_xml_space, skip_whitespace_and_comments};

mod v40;
mod xpath40;
/// The 4.0 owners xpath-parse's grammar builds through (cl plan-0366).
pub use v40::{implicit_variable, let_destructuring, otherwise_form};
use super::peg::{Kid, Mode, Node, Peg};
use super::sx::Sx;
use super::write::FN_URI;
use std::rc::Rc;

/// A static error the reader raises, or a production it has no action for
/// (code "unsupported").
#[derive(Clone, Debug, PartialEq)]
pub struct ReadError {
    pub code: String,
    pub message: String,
}

pub type R = Result<Sx, ReadError>;

pub fn err<T>(code: &str, message: impl Into<String>) -> Result<T, ReadError> {
    Err(ReadError { code: code.into(), message: message.into() })
}

const XQUERY_NS: &str = "http://www.w3.org/2012/xquery";

/// cl plan-0490: the code of a refusal BY NAME of an XQuery Update Facility
/// 3.0 form (cl plan-0477 F4 (1)). The merged grammar reads each updating
/// form (gen::merge_extension), and the reader refused it with this code
/// and the form's name — never the grammar's generic XPST0003 — until its
/// evaluator was built: since cl plan-0573 every form is read, and the code
/// is what a runner counts a form not yet by (xpath-ir's plan::XQUF_EVAL).
pub const XQUF_EVAL: &str = "xquf-eval";

/// +XQX-PREDECLARED-NAMESPACES+ (XQuery 3.1 §2.1.1).
pub const XQX_PREDECLARED: &[(&str, &str)] = &[
    ("xml", "http://www.w3.org/XML/1998/namespace"),
    ("xs", "http://www.w3.org/2001/XMLSchema"),
    ("xsi", "http://www.w3.org/2001/XMLSchema-instance"),
    ("fn", "http://www.w3.org/2005/xpath-functions"),
    ("math", "http://www.w3.org/2005/xpath-functions/math"),
    ("map", "http://www.w3.org/2005/xpath-functions/map"),
    ("array", "http://www.w3.org/2005/xpath-functions/array"),
    ("err", "http://www.w3.org/2005/xqt-errors"),
    ("local", "http://www.w3.org/2005/xquery-local-functions"),
];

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

fn kw(k: &'static str) -> Sx {
    Sx::Kw(k)
}

fn form(k: &'static str, args: Vec<Sx>) -> Sx {
    Sx::form(k, args)
}

/// COPY-MODIFY-IR (cl plan-0534, the CL reader's and Swift's): `copy $v :=
/// S, … modify M return R' (XQUF 3.0 §5.6) as a FLWOR whose let clauses
/// bind each copy, (:xquf-copy S), and whose return clause is (:xquf-modify
/// ((:variable V) …) M R) — so the copy clause's variables are bound and
/// scoped as a let clause's are.
pub fn copy_modify_ir(bindings: Vec<(Sx, Sx)>, modify: Sx, ret: Sx) -> Sx {
    let mut clauses = vec![kw("flwor")];
    let mut refs = Vec::new();
    for (var, source) in bindings {
        refs.push(form("variable", vec![var.clone()]));
        clauses.push(form("let", vec![var, kw("="), form("xquf-copy", vec![source])]));
    }
    clauses.push(form("return", vec![form("xquf-modify", vec![Sx::list(refs), modify, ret])]));
    Sx::List(clauses)
}

/// The variable TRANSFORM-WITH-IR binds: a name no query can write.
pub fn transform_with_variable() -> Sx {
    Sx::Var(String::new(), "%xquf-transform".into())
}

/// TRANSFORM-WITH-IR (cl plan-0534): `N transform with { U }' is `copy $v
/// := N modify $v!(U) return $v' (XQUF 3.0 §5.7), `$v!(U)' written
/// (:xquf-focus $v U) — a simple map is an other expression (XQUF 3.0
/// §7.13), whose updating operand would be XUST0001 — and `{ }' (MODIFY
/// None) the empty expression.
pub fn transform_with_ir(operand: Sx, modify: Option<Sx>) -> Sx {
    let v = form("variable", vec![transform_with_variable()]);
    let m = match modify {
        Some(u) => form("xquf-focus", vec![v.clone(), u]),
        None => form("sequence", vec![]),
    };
    copy_modify_ir(vec![(transform_with_variable(), operand)], m, v)
}

/// EQNAME-PARTS' answer.
pub enum Name {
    Local(String),
    Prefix(String, String),
    Uri(String, String),
}

/// COLLAPSE-XML-WHITESPACE.
pub fn collapse_ws(s: &str) -> String {
    let mut out = String::new();
    let (mut pending, mut started) = (false, false);
    for c in s.chars() {
        if is_xml_space(c) {
            pending = started;
        } else {
            if pending {
                out.push(' ');
            }
            pending = false;
            started = true;
            out.push(c);
        }
    }
    out
}

/// The reader's state: *SOURCE*, the mode, and the specials the module
/// actions bind.
pub struct Reader<'s> {
    pub src: &'s [char],
    pub mode: Mode,
    /// *READER-NAMESPACES*
    pub ns: Vec<(String, String)>,
    /// *BOUNDARY-SPACE-PRESERVE*
    pub boundary_preserve: bool,
    /// *DEFAULT-FUNCTION-NAMESPACE*
    pub default_fn_ns: Option<String>,
    /// FN::*XML-CHARACTER-VERSION* is "1.1"
    pub xml11: bool,
    /// CK:*LANGUAGE-VERSION* is :4.0 ([`crate::peg::Peg::v40`])
    pub v40: bool,
    /// cl plan-0573: the XQuery Update Facility is on
    /// ([`crate::ReadOptions::update`])
    pub update: bool,
}

type N = Rc<Node>;

impl<'s> Reader<'s> {
    pub fn new(src: &'s [char], mode: Mode) -> Self {
        Reader { src, mode, ns: Vec::new(), boundary_preserve: false, default_fn_ns: None, xml11: false, v40: false, update: false }
    }

    fn xquery(&self) -> bool {
        self.mode == Mode::XQuery
    }

    pub fn text(&self, n: &Node) -> String {
        self.src[n.start..n.end].iter().collect()
    }

    fn op_text(&self, n: &Node) -> String {
        self.text(n).trim_matches(is_xml_space).to_string()
    }

    fn tokens(&self, n: &Node) -> Vec<String> {
        n.kids
            .iter()
            .filter_map(|k| match k {
                Kid::T(s, e) => Some(self.src[*s..*e].iter().collect()),
                _ => None,
            })
            .collect()
    }

    fn has_token(&self, n: &Node, t: &str) -> bool {
        self.tokens(n).iter().any(|x| x == t)
    }

    fn subs(n: &Node) -> Vec<&N> {
        n.subs().collect()
    }

    fn unsupported<T>(&self, n: &Node) -> Result<T, ReadError> {
        err("unsupported", format!("no s-xquery action for [{}] {} — {:?}", n.number(), n.name(), self.text(n)))
    }

    /// TRANSFORM.
    pub fn transform(&mut self, n: &Node) -> R {
        use p::*;
        let pr = n.prod;
        macro_rules! is {
            ($($x:ident)|+) => { $(pr == $x)||+ };
        }
        if Self::draft_only(n) {
            return self.transform_40(n);
        }
        if is!(OrExpr) {
            return self.ladder(n, &[("or", "or")]);
        }
        if is!(AndExpr) {
            return self.ladder(n, &[("and", "and")]);
        }
        if is!(ComparisonExpr) {
            return self.ladder(
                n,
                &[
                    ("=", "="),
                    ("!=", "/="),
                    ("<", "<"),
                    ("<=", "<="),
                    (">", ">"),
                    (">=", ">="),
                    ("eq", "eq"),
                    ("ne", "ne"),
                    ("lt", "lt"),
                    ("le", "le"),
                    ("gt", "gt"),
                    ("ge", "ge"),
                    ("is", "is"),
                    ("<<", "precedes"),
                    (">>", "follows"),
                    // XQuery 4.0's NodeComp, read only when the 4.0
                    // production is (cl plan-0353)
                    ("precedes", "precedes"),
                    ("follows", "follows"),
                    ("is-not", "is-not"),
                    ("precedes-or-is", "precedes-or-is"),
                    ("follows-or-is", "follows-or-is"),
                ],
            );
        }
        if is!(StringConcatExpr) {
            return self.ladder(n, &[("||", "string-concat")]);
        }
        if is!(AdditiveExpr) {
            return self.ladder(n, &[("+", "+"), ("-", "-")]);
        }
        if is!(MultiplicativeExpr) {
            // and XQuery 4.0's two synonyms, read only when the 4.0
            // production is (cl plan-0353)
            return self.ladder(n, &[("*", "*"), ("div", "div"), ("idiv", "idiv"), ("mod", "mod"), ("×", "*"), ("÷", "div")]);
        }
        if is!(UnionExpr) {
            return self.ladder(n, &[("union", "union"), ("|", "union")]);
        }
        if is!(IntersectExceptExpr) {
            return self.ladder(n, &[("intersect", "intersect"), ("except", "except")]);
        }
        if is!(SimpleMapExpr) {
            return self.ladder(n, &[("!", "simple-map")]);
        }
        if is!(RangeExpr) {
            return self.ladder(n, &[("to", "to")]);
        }
        if is!(UnaryExpr) {
            let mut e = self.transform(Self::subs(n)[0])?;
            for op in self.tokens(n).iter().rev() {
                e = if op == "-" { form("neg", vec![e]) } else { form("pos", vec![e]) };
            }
            return Ok(e);
        }
        if is!(ArrowExpr) {
            return self.arrow(n);
        }
        if is!(Expr) {
            let parts = Self::subs(n).into_iter().map(|s| self.transform(s)).collect::<Result<Vec<_>, _>>()?;
            if parts.len() > 1 {
                let mut v = vec![kw("sequence")];
                for x in parts {
                    v.extend(sequence_members(x));
                }
                return Ok(Sx::List(v));
            }
            return Ok(parts.into_iter().next().unwrap());
        }
        if is!(IfExpr) {
            let condition = self.transform(n.child(Expr).unwrap())?;
            let (then, otherwise) = self.conditional_branches(n)?;
            return Ok(form("if", vec![condition, then, otherwise]));
        }
        if is!(SwitchExpr) {
            return self.switch_expression(n);
        }
        if is!(SwitchCaseClause) {
            let vals = n.children(SwitchCaseOperand).into_iter().map(|c| self.transform(c)).collect::<Result<Vec<_>, _>>()?;
            return Ok(form("case", vec![Sx::list(vals), self.transform(n.child(ExprSingle).unwrap())?]));
        }
        if is!(TypeswitchExpr) {
            let mut v = vec![kw("typeswitch"), self.transform(n.child(Expr).unwrap())?];
            for c in n.children(CaseClause) {
                v.push(self.transform(c)?);
            }
            let body = self.transform(n.child(ExprSingle).unwrap())?;
            v.push(match self.typeswitch_binding(n)? {
                Some(var) => form("default", vec![kw("as"), var, body]),
                None => form("default", vec![body]),
            });
            return Ok(Sx::List(v));
        }
        if is!(CaseClause) {
            let ty = self.transform(n.child(SequenceTypeUnion).unwrap())?;
            let body = self.transform(n.child(ExprSingle).unwrap())?;
            return Ok(match self.typeswitch_binding(n)? {
                Some(var) => form("case", vec![kw("as"), var, ty, body]),
                None => form("case", vec![ty, body]),
            });
        }
        if is!(SequenceTypeUnion) {
            let ts = n.children(SequenceType).into_iter().map(|c| self.transform(c)).collect::<Result<Vec<_>, _>>()?;
            return Ok(if ts.len() > 1 { form("type-union", ts) } else { ts.into_iter().next().unwrap() });
        }
        if is!(ParenthesizedExpr) {
            return match Self::subs(n).first() {
                Some(e) => self.transform(e),
                None => Ok(form("sequence", vec![])),
            };
        }
        if is!(ContextItemExpr) {
            return Ok(form("context-item", vec![]));
        }
        if is!(IntegerLiteral) {
            return Ok(form("number", vec![self.integer_value(n)?]));
        }
        if is!(DecimalLiteral) {
            return Ok(form("number", vec![decimal_value(&self.integer_digits(n))]));
        }
        if is!(DoubleLiteral) {
            let t = self.integer_digits(n);
            let v: f64 = t.parse().map_err(|_| ReadError { code: "XPST0003".into(), message: format!("double {t}") })?;
            return Ok(form("number", vec![if v.is_infinite() { kw("+inf") } else { Sx::Dbl(v) }]));
        }
        if is!(StringLiteral) {
            return Ok(form("literal", vec![Sx::Str(self.string_literal_value(&self.text(n))?)]));
        }
        if is!(VarRef) {
            return Ok(form("variable", vec![self.var_symbol(n.child(VarName).unwrap())?]));
        }
        if is!(FunctionCall) {
            let args = self.argument_list_ir(n.child(ArgumentList).unwrap(), true)?;
            let mut v = vec![kw("call"), self.function_name(n.child(EQName).unwrap())?];
            v.extend(args);
            return Ok(Sx::List(v));
        }
        if is!(NamedFunctionRef) {
            return Ok(form("named-fn-ref", vec![self.function_name(n.child(EQName).unwrap())?, self.integer_value(n.child(IntegerLiteral).unwrap())?]));
        }
        if is!(InlineFunctionExpr) {
            return self.inline_function(n);
        }
        if is!(PathExpr) {
            return self.path_expr(n);
        }
        if is!(RelativePathExpr) {
            let steps = self.path_steps(n)?;
            return Ok(if steps.len() > 1 {
                let mut it = steps.into_iter();
                let first = it.next().unwrap();
                path_form(first, it.collect())
            } else {
                steps.into_iter().next().unwrap()
            });
        }
        if is!(AxisStep) {
            let mut step = self.transform(Self::subs(n)[0])?;
            if let Sx::List(v) = &mut step {
                if let Some(pl) = n.child(PredicateList) {
                    for pd in pl.subs() {
                        v.push(self.transform(pd)?);
                    }
                }
            }
            return Ok(axis_step_form(step));
        }
        if is!(ForwardStep) || is!(AbbrevForwardStep) {
            return self.axis_step(n);
        }
        if is!(ReverseStep) {
            if n.child(AbbrevReverseStep).is_some() {
                return Ok(form("parent", vec![kw("node")]));
            }
            return self.axis_step(n);
        }
        if is!(TypeDeclaration) {
            return self.transform(n.child(SequenceType).unwrap());
        }
        if is!(SequenceType) {
            return match n.child(ItemType) {
                None => Ok(form("seq-type", vec![form("kind-test", vec![kw("empty-sequence")])])),
                Some(item) => {
                    let it = self.transform(item)?;
                    Ok(match n.child(OccurrenceIndicator) {
                        Some(o) => {
                            let k = match self.op_text(o).as_str() {
                                "?" => "?",
                                "*" => "*",
                                _ => "+",
                            };
                            form("seq-type", vec![it, kw(k)])
                        }
                        None => form("seq-type", vec![it]),
                    })
                }
            };
        }
        if is!(ItemType) {
            return match Self::subs(n).first() {
                Some(k) => self.transform(k),
                None => Ok(form("kind-test", vec![kw("item")])),
            };
        }
        if is!(AtomicOrUnionType) {
            // under 4.0 also matched by the draft's EnumerationType
            if n.child(StringLiteral).is_some() {
                return self.enumeration(n);
            }
            return self.atomic_type(n);
        }
        if is!(AnyKindTest) {
            return Ok(form("kind-test", vec![kw("node")]));
        }
        if is!(DocumentTest) {
            return self.document_test(n);
        }
        if is!(TextTest) {
            return Ok(form("kind-test", vec![kw("text")]));
        }
        if is!(CommentTest) {
            return Ok(form("kind-test", vec![kw("comment")]));
        }
        if is!(NamespaceNodeTest) {
            return Ok(form("kind-test", vec![kw("namespace-node")]));
        }
        if is!(PITest) {
            let target = if let Some(nc) = n.child(NCName) {
                Some(self.op_text(nc))
            } else if let Some(l) = n.child(StringLiteral) {
                Some(self.string_literal_value(&self.text(l))?)
            } else {
                None
            };
            let mut v = vec![kw("kind-test"), kw("processing-instruction")];
            if let Some(t) = target {
                v.push(Sx::Str(collapse_ws(&t)));
            }
            return Ok(Sx::List(v));
        }
        if is!(AttributeTest) {
            return self.attribute_test(n);
        }
        if is!(SchemaAttributeTest) {
            return Ok(form("kind-test", vec![kw("schema-attribute"), self.kind_test_name(n.child(AttributeDeclaration).unwrap())?]));
        }
        if is!(ElementTest) {
            return self.element_test(n);
        }
        if is!(SchemaElementTest) {
            return Ok(form("kind-test", vec![kw("schema-element"), self.kind_test_name(n.child(ElementDeclaration).unwrap())?]));
        }
        if is!(FunctionTest) {
            let inner = Self::subs(n).into_iter().find(|s| s.prod == AnyFunctionTest || s.prod == TypedFunctionTest).unwrap();
            let mut test = self.transform(inner)?;
            let names = n.children(Annotation).into_iter().map(|a| self.annotation_name(a)).collect::<Result<Vec<_>, _>>()?;
            refuse_annotations("function-test", &names)?;
            if !names.is_empty() {
                // each annotation as CL's reader writes it (ANNOTATION-IR:
                // its name's pair, then its values; cl plan-0536, decision
                // 932 — until then a bare pair, its values dropped)
                let mut annotations = Vec::new();
                for a in n.children(Annotation) {
                    annotations.push(self.annotation_ir(a)?);
                }
                if let Sx::List(v) = &mut test {
                    v.push(kw("annotations"));
                    v.push(Sx::List(annotations));
                }
            }
            // cl plan-0573: while the facility is on, what the test's
            // updating function assertion admits (XQUF 3.0 §2.3.2; CL's
            // ANNOTATED-FUNCTION-TEST and UPDATING-ASSERTION-ADMITS)
            if self.update {
                let mut assertions = Vec::new();
                for a in n.children(Annotation) {
                    assertions.push(self.annotation_ir(a)?);
                }
                if let Sx::List(v) = &mut test {
                    v.push(kw("updating-admits"));
                    v.push(kw(updating_admits(&assertions)));
                }
            }
            return Ok(test);
        }
        if is!(AnyFunctionTest) {
            return Ok(form("function-test", vec![kw("wildcard")]));
        }
        if is!(TypedFunctionTest) {
            return self.typed_function_test(n);
        }
        if is!(AnyMapTest) {
            return Ok(form("map-test", vec![]));
        }
        if is!(TypedMapTest) {
            return self.typed_map_test(n);
        }
        if is!(AnyArrayTest) {
            return Ok(form("array-test", vec![]));
        }
        if is!(TypedArrayTest) {
            return Ok(form("array-test", vec![self.transform(n.child(SequenceType).unwrap())?]));
        }
        if is!(ParenthesizedItemType) {
            // under 4.0 also matched by the draft's ChoiceItemType
            // (PARSER:CHOICE-ITEM-TYPE: one ItemType is itself)
            let mut alts = n.children(ItemType).into_iter().map(|i| self.transform(i)).collect::<Result<Vec<_>, _>>()?;
            if alts.len() == 1 {
                return Ok(alts.pop().unwrap());
            }
            let mut v = vec![kw("choice-type")];
            v.extend(alts);
            return Ok(Sx::List(v));
        }
        if is!(InstanceofExpr) || is!(TreatExpr) {
            let operand = self.transform(Self::subs(n)[0])?;
            return Ok(match n.child(SequenceType) {
                Some(st) => form(if is!(InstanceofExpr) { "instance-of" } else { "treat" }, vec![operand, self.transform(st)?]),
                None => operand,
            });
        }
        if is!(CastableExpr) || is!(CastExpr) {
            let operand = self.transform(Self::subs(n)[0])?;
            let head = if is!(CastExpr) { "cast" } else { "castable" };
            return Ok(match (n.child(SingleType), n.child(super::grammar40::p::CastTarget)) {
                (Some(st), _) => form(head, vec![operand, self.single_type(st)?]),
                (None, Some(t)) => form(head, vec![operand, self.cast_target(t)?]),
                (None, None) => operand,
            });
        }
        if is!(Predicate) {
            return self.transform(n.child(Expr).unwrap());
        }
        if is!(PostfixExpr) {
            let parts = Self::subs(n);
            let base = self.transform(parts[0])?;
            if parts.len() == 1 {
                return Ok(base);
            }
            // a 4.0 method call's NCName among the postfixes
            if parts.iter().any(|x| x.prod == NCName) {
                return self.postfix_40(base, &parts[1..]);
            }
            let mut steps = Vec::new();
            for q in &parts[1..] {
                steps.push(self.postfix_step(q)?);
            }
            return Ok(postfix_chain(base, steps));
        }
        if is!(UnaryLookup) {
            return Ok(form("filter", vec![form("context-item", vec![]), form("lookup-op", vec![self.key_specifier(n.child(KeySpecifier).unwrap())?])]));
        }
        if is!(ArgumentPlaceholder) {
            return Ok(form("placeholder", vec![]));
        }
        if is!(FLWORExpr) {
            let mut clauses = Vec::new();
            for c in Self::subs(n) {
                clauses.extend(self.flwor_clauses(c)?);
            }
            return Ok(canonical_flwor(clauses));
        }
        if is!(WindowClause) {
            return self.window_clause(Self::subs(n)[0]);
        }
        if is!(DirElemConstructor) {
            return self.dir_element(n);
        }
        if is!(CastableExpr) {
            unreachable!()
        }
        if is!(ValidateExpr) {
            let expr = self.transform(n.child(Expr).unwrap())?;
            if let Some(t) = n.child(TypeName) {
                let text = self.op_text(t);
                let name = match text.find(':') {
                    Some(c) => form("qname", vec![Sx::str(&text[..c]), Sx::str(&text[c + 1..])]),
                    None => Sx::Str(text),
                };
                return Ok(form("validate", vec![expr, kw("type"), name]));
            }
            let lax = n.child(ValidationMode).is_some_and(|m| self.op_text(m) == "lax");
            return Ok(form("validate", vec![expr, kw("mode"), kw(if lax { "lax" } else { "strict" })]));
        }
        if is!(ExtensionExpr) {
            let mut names = Vec::new();
            for pr in n.children(Pragma) {
                names.push(self.pragma_name(pr)?);
            }
            return match n.child(Expr) {
                Some(e) => Ok(form("extension", vec![Sx::List(names), self.transform(e)?])),
                None => err("XQST0079", "an extension expression with no recognised pragma has no expression in its braces"),
            };
        }
        if is!(OrderedExpr) || is!(UnorderedExpr) {
            return self.transform(n.child(EnclosedExpr).unwrap());
        }
        if is!(StringConstructor) {
            let content = n.child(StringConstructorContent).unwrap();
            let mut parts = Vec::new();
            for part in content.subs() {
                if part.prod == StringConstructorChars {
                    parts.push(Some(Sx::Str(self.text(part))));
                } else {
                    parts.push(match part.child(Expr) {
                        Some(e) => Some(self.transform(e)?),
                        None => None,
                    });
                }
            }
            return Ok(string_parts_expression(parts));
        }
        if is!(MapConstructor) {
            let mut v = vec![kw("map-ctor")];
            for e in n.children(MapConstructorEntry) {
                v.push(self.map_entry(e)?);
            }
            return Ok(Sx::List(v));
        }
        if is!(EnclosedExpr) {
            return match n.child(Expr) {
                Some(e) => self.transform(e),
                None => Ok(form("sequence", vec![])),
            };
        }
        if is!(DirPIConstructor) {
            let data = match n.child(DirPIContents) {
                Some(c) => self.text(c),
                None => String::new(),
            };
            return Ok(pi_constructor(Sx::Str(self.op_text(n.child(PITarget).unwrap())), form("literal", vec![Sx::Str(data)])));
        }
        if is!(DirCommentConstructor) {
            let data = match n.child(DirCommentContents) {
                Some(c) => self.text(c),
                None => String::new(),
            };
            return Ok(form("comment", vec![form("literal", vec![Sx::Str(data)])]));
        }
        if is!(CompDocConstructor) {
            return Ok(form("document", vec![kw("content"), Sx::List(vec![self.transform(n.child(EnclosedExpr).unwrap())?])]));
        }
        if is!(CompElemConstructor) {
            let content = n.child(EnclosedContentExpr).and_then(|c| c.child(EnclosedExpr)).and_then(|e| e.child(Expr));
            // an element constructor there is marked: the content is an
            // enclosed expression's, its element a copy (cl plan-0649)
            let content = match content {
                Some(c) => vec![self.transform(c)?.enclosed_content_item()],
                None => vec![],
            };
            let (name, namespace) = self.computed_name(n)?;
            return Ok(element_constructor(name, namespace, Vec::new(), Vec::new(), content));
        }
        if is!(CompAttrConstructor) {
            let (name, namespace) = self.computed_name(n)?;
            let value = self.transform(n.child(EnclosedExpr).unwrap())?;
            return Ok(attribute_constructor(name, namespace, value));
        }
        if is!(CompNamespaceConstructor) {
            // under 4.0, "namespace" CompNodeNCName EnclosedExpr
            if let Some((ncname, expr)) = self.computed_name_nodes(n, super::grammar40::p::CompNodeNCName, super::grammar40::p::MarkedNCName, super::grammar40::p::UnreservedNCName, NCName)? {
                let uri = self.transform(n.child(EnclosedExpr).unwrap())?;
                let mut v = vec![kw("namespace")];
                if let Some(nc) = ncname {
                    v.push(kw("prefix"));
                    v.push(Sx::Str(self.op_text(nc)));
                } else if let Some(e) = expr {
                    v.push(kw("prefix-expr"));
                    v.push(self.transform(e)?);
                }
                v.push(kw("uri"));
                v.push(uri);
                return Ok(Sx::List(v));
            }
            let uri = self.transform(n.child(EnclosedURIExpr).unwrap())?;
            let mut v = vec![kw("namespace")];
            if let Some(px) = n.child(Prefix) {
                v.push(kw("prefix"));
                v.push(Sx::Str(self.op_text(px)));
            } else if let Some(pe) = n.child(EnclosedPrefixExpr) {
                v.push(kw("prefix-expr"));
                v.push(self.transform(pe)?);
            }
            v.push(kw("uri"));
            v.push(uri);
            return Ok(Sx::List(v));
        }
        if is!(CompTextConstructor) {
            return Ok(form("text", vec![self.transform(n.child(EnclosedExpr).unwrap())?]));
        }
        if is!(CompCommentConstructor) {
            return Ok(form("comment", vec![self.transform(n.child(EnclosedExpr).unwrap())?]));
        }
        if is!(CompPIConstructor) {
            // under 4.0 the target is the draft's CompNodeNCName
            if let Some((ncname, expr)) = self.computed_name_nodes(n, super::grammar40::p::CompNodeNCName, super::grammar40::p::MarkedNCName, super::grammar40::p::UnreservedNCName, NCName)? {
                let target = match (ncname, expr) {
                    (Some(nc), _) => Sx::Str(self.op_text(nc)),
                    (None, Some(e)) => self.transform(e)?,
                    (None, None) => return self.unsupported(n),
                };
                return Ok(pi_constructor(target, self.transform(n.child(EnclosedExpr).unwrap())?));
            }
            let target = match n.child(NCName) {
                Some(nc) => Sx::Str(self.op_text(nc)),
                None => self.transform(n.child(Expr).unwrap())?,
            };
            return Ok(pi_constructor(target, self.transform(n.child(EnclosedExpr).unwrap())?));
        }
        if is!(TryCatchExpr) {
            let mut v = vec![kw("try"), self.transform(n.child(TryClause).unwrap())?];
            for c in n.children(CatchClause) {
                v.push(self.transform(c)?);
            }
            // the draft's FinallyClause (C3a)
            if let Some(f) = self.finally_clause(n)? {
                v.push(f);
            }
            return Ok(Sx::List(v));
        }
        if is!(TryClause) {
            return self.transform(n.child(EnclosedTryTargetExpr).unwrap());
        }
        if is!(CatchClause) {
            let handler = self.transform(n.child(EnclosedExpr).unwrap())?;
            let mut tests = Vec::new();
            for t in n.child(CatchErrorList).unwrap().children(NameTest) {
                tests.push(self.catch_name_test(t)?);
            }
            return Ok(if tests.is_empty() { form("catch", vec![kw("any"), handler]) } else { form("catch", vec![Sx::List(tests), handler]) });
        }
        if is!(SquareArrayConstructor) {
            let mut v = vec![kw("square-array")];
            for e in n.children(ExprSingle) {
                v.push(self.transform(e)?);
            }
            return Ok(Sx::List(v));
        }
        if is!(CurlyArrayConstructor) {
            let c = self.transform(n.child(EnclosedExpr).unwrap())?;
            return Ok(form("curly-array", vec![if c.is_nil() { form("sequence", vec![]) } else { c }]));
        }
        if is!(QuantifiedExpr) {
            let head = if self.has_token(n, "every") { "every" } else { "some" };
            let mut clauses = Vec::new();
            let (mut var, mut ty): (Option<&N>, Option<Sx>) = (None, None);
            let subs = Self::subs(n);
            for c in &subs {
                // the XPath 4.0 draft's QuantifierBinding (cl plan-0360)
                if c.prod == super::grammar40::p::QuantifierBinding {
                    clauses.push(self.quantifier_binding(c)?);
                } else if c.prod == VarName {
                    var = Some(c);
                    ty = None;
                } else if c.prod == TypeDeclaration {
                    ty = Some(self.transform(c)?);
                } else if c.prod == ExprSingle {
                    if let Some(v) = var.take() {
                        let name = self.var_symbol(v)?;
                        let e = self.transform(c)?;
                        clauses.push(match ty.take() {
                            Some(t) => form("binding", vec![name, e, kw("type"), t]),
                            None => form("binding", vec![name, e]),
                        });
                    }
                }
            }
            let sat = self.transform(subs.last().unwrap())?;
            return Ok(form(head, vec![Sx::list(clauses), sat]));
        }
        if is!(Module) {
            return self.module(n);
        }
        if is!(MainModule) {
            return self.main_module(n);
        }
        if is!(LibraryModule) {
            return self.library_module(n);
        }
        // cl plan-0517 (decision 849): the Selvedge slice reads `replace
        // value of node' as the CL reader writes it (src/xquery-update
        // actions.lisp), (:xquf-replace-value TARGET WITH) — XQUF 3.0
        // §5.3.2; `replace node' and every other updating form are still
        // refused by name
        if is!(ReplaceExpr) && self.has_token(n, "value") {
            let subs = Self::subs(n);
            if subs.len() != 2 {
                return self.unsupported(n);
            }
            return Ok(form("xquf-replace-value", vec![self.transform(subs[0])?, self.transform(subs[1])?]));
        }
        // cl plan-0534 (decision 877): copy modify (XQUF 3.0 §5.6) and
        // transform with (XQUF 3.0 §5.7; XQuery 4.0's TransformWithExpr, the
        // same production in either grammar) as the CL reader writes them
        // (src/xquery-update actions.lisp COPY-MODIFY-IR,
        // TRANSFORM-WITH-IR); the forms their clauses hold are read, or
        // refused by name, as anywhere else
        if is!(CopyModifyExpr) {
            let mut vars = Vec::new();
            for v in n.children(p::VarName) {
                vars.push(self.var_symbol(v)?);
            }
            let mut exprs = Vec::new();
            for e in n.children(p::ExprSingle) {
                exprs.push(self.transform(e)?);
            }
            if exprs.len() != vars.len() + 2 {
                return self.unsupported(n);
            }
            let ret = exprs.pop().expect("a return clause");
            let modify = exprs.pop().expect("a modify clause");
            return Ok(copy_modify_ir(vars.into_iter().zip(exprs).collect(), modify, ret));
        }
        if is!(TransformWithExpr) && self.has_token(n, "transform") {
            let Some(first) = Self::subs(n).first().copied() else { return self.unsupported(n) };
            let operand = self.transform(first)?;
            let modify = match n.child(p::Expr) {
                Some(e) => Some(self.transform(e)?),
                None => None,
            };
            return Ok(transform_with_ir(operand, modify));
        }
        // cl plan-0573 (decision 959): the remaining forms as the CL reader
        // writes them (src/xquery-update actions.lisp): (:xquf-insert
        // POSITION SOURCE TARGET), XQUF 3.0 §5.1; (:xquf-delete TARGET), XQUF
        // 3.0 §5.2; (:xquf-replace-node TARGET WITH), XQUF 3.0 §5.3;
        // (:xquf-rename TARGET NEW-NAME), XQUF 3.0 §5.4; (:xquf-invoke-updating
        // FUNCTION (ARGUMENT …)), XQUF 3.0 §5.5
        if is!(InsertExpr) {
            let (Some(source), Some(choice), Some(target)) = (n.child(p::SourceExpr), n.child(p::InsertExprTargetChoice), n.child(p::TargetExpr)) else { return self.unsupported(n) };
            let tokens = self.tokens(choice);
            let has = |t: &str| tokens.iter().any(|x| x == t);
            // INSERT-TARGET-POSITION
            let position = if has("first") {
                "as-first"
            } else if has("last") {
                "as-last"
            } else if has("into") {
                "into"
            } else if has("after") {
                "after"
            } else {
                "before"
            };
            return Ok(form("xquf-insert", vec![kw(position), self.transform(source)?, self.transform(target)?]));
        }
        if is!(DeleteExpr) {
            let Some(target) = n.child(p::TargetExpr) else { return self.unsupported(n) };
            return Ok(form("xquf-delete", vec![self.transform(target)?]));
        }
        if is!(ReplaceExpr) {
            let (Some(target), Some(with)) = (n.child(p::TargetExpr), n.child(p::ExprSingle)) else { return self.unsupported(n) };
            return Ok(form("xquf-replace-node", vec![self.transform(target)?, self.transform(with)?]));
        }
        if is!(RenameExpr) {
            let (Some(target), Some(name)) = (n.child(p::TargetExpr), n.child(p::NewNameExpr)) else { return self.unsupported(n) };
            return Ok(form("xquf-rename", vec![self.transform(target)?, self.transform(name)?]));
        }
        if is!(UpdatingFunctionCall) {
            let Some(primary) = n.child(p::PrimaryExpr) else { return self.unsupported(n) };
            let function = self.transform(primary)?;
            let mut arguments = Vec::new();
            for a in n.children(p::ExprSingle) {
                arguments.push(self.transform(a)?);
            }
            return Ok(form("xquf-invoke-updating", vec![function, Sx::list(arguments)]));
        }
        // the pass-through rule: one sub-production and no terminal
        let subs = Self::subs(n);
        if subs.len() == 1 && !n.kids.iter().any(|k| matches!(k, Kid::T(..))) {
            return self.transform(subs[0]);
        }
        self.unsupported(n)
    }

    fn ladder(&mut self, n: &Node, ops: &[(&str, &'static str)]) -> R {
        let mut it = n.kids.iter();
        let first = match it.next() {
            Some(Kid::N(x)) => x.clone(),
            _ => return self.unsupported(n),
        };
        let mut acc = self.transform(&first)?;
        while let Some(op) = it.next() {
            let op = match op {
                Kid::T(s, e) => self.src[*s..*e].iter().collect::<String>(),
                Kid::N(x) => self.op_text(x),
            };
            let op = op.trim_matches(is_xml_space).to_string();
            let rhs = match it.next() {
                Some(Kid::N(x)) => self.transform(&x.clone())?,
                _ => return self.unsupported(n),
            };
            let ir = ops.iter().find(|(o, _)| o.eq_ignore_ascii_case(&op)).map(|(_, k)| *k);
            match ir {
                Some(k) => acc = form(k, vec![acc, rhs]),
                None => return err("internal", format!("operator {op} is not in the table for {}", n.name())),
            }
        }
        Ok(acc)
    }

    fn arrow(&mut self, n: &Node) -> R {
        let parts = Self::subs(n);
        let mut acc = self.transform(parts[0])?;
        let mut i = 1;
        while i + 1 < parts.len() + 1 && i < parts.len() {
            let spec = parts[i];
            // the XQuery 4.0 draft's ArrowExpr: one node per arrow
            if spec.prod == super::grammar40::p::SequenceArrowTarget || spec.prod == super::grammar40::p::MappingArrowTarget {
                acc = self.arrow_target(spec, acc)?;
                i += 1;
                continue;
            }
            let args = self.argument_list_ir(parts[i + 1], spec.child(p::EQName).is_some())?;
            acc = match spec.child(p::EQName) {
                Some(name) => {
                    let mut v = vec![kw("call"), self.function_name(name)?, acc];
                    v.extend(args);
                    Sx::List(v)
                }
                None => {
                    let f = self.transform(Self::subs(spec)[0])?;
                    let mut call = vec![kw("dynamic-call"), acc];
                    call.extend(args);
                    postfix_chain(f, vec![Sx::List(call)])
                }
            };
            i += 2;
        }
        Ok(acc)
    }

    fn integer_value(&self, n: &Node) -> R {
        let t = self.integer_digits(n);
        let d = t.trim_start_matches('0');
        Ok(Sx::Int(if d.is_empty() { "0".into() } else { d.to_string() }))
    }

    /// STRING-LITERAL-VALUE: the delimiters off, doubled quotes undone,
    /// and in XQuery the references expanded.
    pub fn string_literal_value(&self, raw: &str) -> Result<String, ReadError> {
        let cs: Vec<char> = raw.chars().collect();
        let q = cs[0];
        let body: String = cs[1..cs.len() - 1].iter().collect();
        self.expand_references(&body, Some(q))
    }

    /// EXPAND-REFERENCES (XQuery); in XPath mode only the doubled quote.
    fn expand_references(&self, body: &str, quote: Option<char>) -> Result<String, ReadError> {
        let cs: Vec<char> = body.chars().collect();
        let mut out = String::new();
        let mut i = 0;
        while i < cs.len() {
            let c = cs[i];
            if Some(c) == quote && i + 1 < cs.len() && cs[i + 1] == c {
                out.push(c);
                i += 2;
            } else if c == '&' && self.xquery() {
                let end = cs[i..].iter().position(|x| *x == ';').map(|e| e + i).unwrap_or(cs.len() - 1);
                let r: String = cs[i..=end].iter().collect();
                out.push_str(&self.expand_entity(&r)?);
                i = end + 1;
            } else {
                out.push(c);
                i += 1;
            }
        }
        Ok(out)
    }

    /// EXPAND-ENTITY, with CHAR-REFERENCE-CHAR's XQST0090: a reference to a
    /// C0 control identifies a Char under XML 1.1 and under 4.0 whatever the
    /// version (FN::PERMITTED-UNDER-40-P; since cl plan-0355, decision 581:
    /// until then XQST0090 under 4.0 with the 1.0 binding).
    fn expand_entity(&self, r: &str) -> Result<String, ReadError> {
        Ok(match r {
            "&amp;" => "&".into(),
            "&lt;" => "<".into(),
            "&gt;" => ">".into(),
            "&quot;" => "\"".into(),
            "&apos;" => "'".into(),
            _ if r.starts_with("&#") => {
                let hex = r[2..].starts_with('x') || r[2..].starts_with('X');
                let digits = &r[if hex { 3 } else { 2 }..r.len() - 1];
                let code = u32::from_str_radix(digits, if hex { 16 } else { 10 }).unwrap_or(u32::MAX);
                let ok = match code {
                    0x9 | 0xA | 0xD => true,
                    0x1..=0x1F => self.xml11 || self.v40,
                    0x20..=0xD7FF | 0xE000..=0xFFFD | 0x10000..=0x10FFFF => true,
                    _ => false,
                };
                match char::from_u32(code).filter(|_| ok) {
                    Some(c) => c.to_string(),
                    None => {
                        return err("XQST0090", format!("character reference {r} does not identify a Char of XML {}", if self.xml11 { "1.1" } else { "1.0" }));
                    }
                }
            }
            _ => r.into(),
        })
    }

    fn eqname_node<'n>(&self, n: &'n Node) -> Result<&'n Node, ReadError> {
        let mut n = n;
        while n.prod != p::EQName {
            let kids = Self::subs(n);
            if kids.len() != 1 {
                return err("internal", format!("no EQName beneath {}", n.name()));
            }
            n = kids[0];
        }
        Ok(n)
    }

    fn braced_uri_value(&self, b: &Node) -> Result<String, ReadError> {
        let t = self.op_text(b);
        let cs: Vec<char> = t.chars().collect();
        let inner: String = cs[2..cs.len() - 1].iter().collect();
        Ok(collapse_ws(&self.expand_references(&inner, None)?))
    }

    pub fn eqname_parts(&self, n: &Node) -> Result<Name, ReadError> {
        let e = self.eqname_node(n)?;
        if let Some(u) = e.child(p::URIQualifiedName) {
            let uri = self.braced_uri_value(u.child(p::BracedURILiteral).unwrap())?;
            let names = u.children(p::NCName);
            let local = names.last().map(|x| self.op_text(x)).unwrap_or_default();
            // a 4.0 URIQualifiedName's prefix (PARSER:URI-QUALIFIED-NAME-PREFIX)
            if names.len() > 1 && uri.is_empty() {
                return err("XPST0154", format!("the URIQualifiedName Q{{}}{}:… has a prefix and no namespace URI", self.op_text(names[0])));
            }
            return Ok(Name::Uri(uri, local));
        }
        let t = self.op_text(e);
        Ok(match t.find(':') {
            Some(c) => Name::Prefix(t[..c].to_string(), t[c + 1..].to_string()),
            None => Name::Local(t),
        })
    }

    fn predeclared(&self, prefix: &str) -> Option<String> {
        XQX_PREDECLARED.iter().find(|(k, _)| *k == prefix).map(|(_, u)| u.to_string())
    }

    /// VAR-SYMBOL through VARIABLE-NAME.
    pub fn var_symbol(&self, n: &Node) -> R {
        Ok(match self.eqname_parts(n)? {
            Name::Uri(u, l) => Sx::Var(collapse_ws(&u), l),
            Name::Local(l) => Sx::Var(String::new(), l),
            Name::Prefix(q, l) => {
                let uri = self.ns.iter().find(|(k, _)| *k == q).map(|(_, u)| u.clone());
                match uri {
                    Some(u) if !u.is_empty() => Sx::Var(u, l),
                    _ => match self.predeclared(&q) {
                        Some(u) if q.is_empty() == false => Sx::Var(u, l),
                        _ => Sx::Str(format!("{q}:{l}")),
                    },
                }
            }
        })
    }

    /// STATIC-FUNCTION-NAME.
    fn function_name(&self, n: &Node) -> R {
        Ok(match self.eqname_parts(n)? {
            Name::Uri(u, l) => form("qfunc", vec![form("uri", vec![Sx::Str(u)]), Sx::Str(l)]),
            Name::Prefix(q, l) if !q.is_empty() => form("qfunc", vec![Sx::Str(q), Sx::Str(l)]),
            Name::Prefix(_, l) | Name::Local(l) => match &self.default_fn_ns {
                Some(d) if d != FN_URI => form("qfunc", vec![form("uri", vec![Sx::Str(d.clone())]), Sx::Str(l)]),
                _ => Sx::Str(l),
            },
        })
    }

    fn annotation_name(&self, a: &Node) -> Result<(String, String), ReadError> {
        Ok(match self.eqname_parts(a.child(p::EQName).unwrap())? {
            Name::Local(l) => (XQUERY_NS.to_string(), l),
            Name::Uri(u, l) => (collapse_ws(&u), l),
            Name::Prefix(q, l) => {
                let uri = self
                    .ns
                    .iter()
                    .find(|(k, _)| *k == q)
                    .map(|(_, u)| u.clone())
                    .or_else(|| super::write::IMPLICIT_NAMESPACES.iter().find(|(k, _)| *k == q).map(|(_, u)| u.to_string()))
                    .or_else(|| super::write::XQUERY_PREDECLARED.iter().find(|(k, _)| *k == q).map(|(_, u)| u.to_string()));
                (uri.unwrap_or_default(), l)
            }
        })
    }

    /// ANNOTATION-IR: ((URI . LOCAL) VALUE-IR …).
    fn annotation_ir(&mut self, a: &Node) -> R {
        let (u, l) = self.annotation_name(a)?;
        let mut v = vec![Sx::pair(Sx::Str(u), Sx::Str(l))];
        v.extend(self.annotation_values(a)?);
        Ok(Sx::List(v))
    }

    fn inline_function(&mut self, n: &Node) -> R {
        let names = n.children(p::Annotation).into_iter().map(|a| self.annotation_name(a)).collect::<Result<Vec<_>, _>>()?;
        refuse_annotations("inline-function", &names)?;
        let body = self.transform(n.child(p::FunctionBody).unwrap().child(p::EnclosedExpr).unwrap())?;
        let mut annotations = Vec::new();
        for a in n.children(p::Annotation) {
            annotations.push(self.annotation_ir(a)?);
        }
        // INLINE-FUNCTION-SIGNATURE: under 4.0 `fn' and a FunctionSignature,
        // or none at all, a focus function
        let (param_list, return_type, focus) = self.inline_signature(n);
        if focus {
            return Ok(Self::focus_function(body, annotations));
        }
        let mut params = Vec::new();
        if let Some(pl) = param_list {
            for prm in pl.subs() {
                let name = self.var_symbol(prm.child(p::EQName).unwrap())?;
                let ty = match prm.child(p::TypeDeclaration) {
                    Some(t) => self.transform(t)?,
                    None => Sx::Nil,
                };
                params.push(form("fn-param", vec![name, ty]));
            }
        }
        let ret = match return_type {
            Some(s) => self.transform(s)?,
            None => Sx::Nil,
        };
        let mut v = vec![kw("inline-fn"), Sx::list(params), ret, body];
        if !annotations.is_empty() {
            v.push(kw("annotations"));
            v.push(Sx::List(annotations));
        }
        Ok(Sx::List(v))
    }

    fn path_expr(&mut self, n: &Node) -> R {
        let lead = self.tokens(n).into_iter().next();
        let rel = n.child(p::RelativePathExpr);
        let root = form("root", vec![kw("node")]);
        match (lead.as_deref(), rel) {
            (None, Some(r)) => self.transform(r),
            (Some("//"), Some(r)) => {
                let mut steps = vec![form("descendant-or-self", vec![kw("node")])];
                steps.extend(self.path_steps(r)?);
                Ok(path_form(root, steps))
            }
            (_, None) => {
                // not under 4.0, whose DirectConstructor is the terminal
                // (spec:xquery-40#extra-grammatical-constraints)
                if self.xquery() && !self.v40 {
                    let mut peg = Peg::new(self.src, self.mode);
                    let q = skip_whitespace_and_comments(&mut peg, n.end);
                    if self.src.get(q) == Some(&'<') && !matches!(self.src.get(q + 1), Some('=') | Some('<')) {
                        return err("XPST0003", "a RelativePathExpr after the lone slash (xgc: leading-lone-slash)");
                    }
                }
                Ok(path_form(root, vec![]))
            }
            (_, Some(r)) => {
                let steps = self.path_steps(r)?;
                Ok(path_form(root, steps))
            }
        }
    }

    fn path_steps(&mut self, rel: &Node) -> Result<Vec<Sx>, ReadError> {
        let mut out = Vec::new();
        for k in &rel.kids {
            match k {
                Kid::N(x) => out.push(self.transform(x)?),
                Kid::T(s, e) => {
                    let sep: String = self.src[*s..*e].iter().collect();
                    if sep.trim_matches(is_xml_space) == "//" {
                        out.push(form("descendant-or-self", vec![kw("node")]));
                    }
                }
            }
        }
        Ok(out)
    }

    fn axis_step(&mut self, n: &Node) -> R {
        let axis_node = n.child(p::ForwardAxis).or_else(|| n.child(p::ReverseAxis));
        let abbrev = n.child(p::AbbrevForwardStep).or_else(|| n.child(p::AbbrevReverseStep));
        let host: &Node = abbrev.map(|a| &**a).unwrap_or(n);
        let test = host.child(p::NodeTest);
        let axis: &'static str = if let Some(a) = axis_node {
            // the axis node's first terminal, not its text: whitespace or a
            // comment may stand between the name and `::' (XPath 3.1
            // §A.2.4.1 Default Whitespace Handling), `child :: a' (cl
            // plan-0345, AXIS-STEP)
            let t = self.tokens(a).first().cloned().unwrap_or_default().to_ascii_lowercase();
            match AXIS_NAMES.iter().find(|x| **x == t) {
                Some(x) => x,
                None => return err("internal", format!("unknown axis {t}")),
            }
        } else if abbrev.is_some_and(|a| self.has_token(a, "@")) {
            "attribute"
        } else {
            let which = test.and_then(|t| t.child(p::KindTest)).and_then(|k| Self::subs(k).first().map(|x| x.prod));
            match which {
                Some(w) if w == p::AttributeTest || w == p::SchemaAttributeTest => "attribute",
                // XQuery 4.0's default axis for a NamespaceNodeTest is
                // namespace too (spec:xquery-40#abbrev; XQST0134 no longer
                // defined), as ABBREVIATED-DEFAULT-AXIS reads it under :4.0
                // (cl plan-0347)
                Some(w) if w == p::NamespaceNodeTest => {
                    if self.xquery() && !self.v40 {
                        return err("XQST0134", "namespace-node() with no axis selects the namespace axis, which XQuery does not support");
                    }
                    "namespace"
                }
                _ => "child",
            }
        };
        let test = match test {
            Some(t) => self.node_test(t)?,
            None => return self.unsupported(n),
        };
        Ok(form(axis, vec![test]))
    }

    fn node_test(&mut self, t: &Node) -> R {
        if let Some(x) = self.node_test_40(t)? {
            return Ok(x);
        }
        if let Some(k) = t.child(p::KindTest) {
            return self.transform(k);
        }
        let name = t.child(p::NameTest).unwrap();
        if let Some(w) = name.child(p::Wildcard) {
            return self.wildcard(w);
        }
        Ok(match self.eqname_parts(name.child(p::EQName).unwrap())? {
            Name::Uri(u, l) => form("qname-uri", vec![Sx::Str(u), Sx::Str(l)]),
            Name::Prefix(q, l) if !q.is_empty() => form("qname", vec![Sx::Str(q), Sx::Str(l)]),
            Name::Prefix(_, l) | Name::Local(l) => Sx::Str(l),
        })
    }

    fn wildcard(&self, w: &Node) -> R {
        let text = self.op_text(w);
        if let Some(b) = w.child(p::BracedURILiteral) {
            return Ok(form("namespace-uri", vec![Sx::Str(self.braced_uri_value(b)?)]));
        }
        Ok(if text == "*" {
            Sx::Star
        } else if let Some(pre) = text.strip_suffix(":*") {
            form("namespace", vec![Sx::str(pre)])
        } else if let Some(l) = text.strip_prefix("*:") {
            form("wildcard-local", vec![Sx::str(l)])
        } else {
            return err("internal", format!("unreadable Wildcard {text}"));
        })
    }

    fn kind_test_name(&self, n: &Node) -> R {
        Ok(match self.eqname_parts(n)? {
            Name::Uri(u, l) => form("qname-uri", vec![Sx::Str(u), Sx::Str(l)]),
            Name::Prefix(q, l) if !q.is_empty() => form("qname", vec![Sx::Str(q), Sx::Str(l)]),
            Name::Prefix(_, l) | Name::Local(l) => Sx::List(vec![Sx::Str(l)]),
        })
    }

    fn name_or_wildcard(&self, n: &Node) -> R {
        if n.subs().next().is_some() {
            self.kind_test_name(n)
        } else {
            Ok(Sx::Star)
        }
    }

    fn atomic_type(&self, n: &Node) -> R {
        Ok(match self.eqname_parts(n)? {
            Name::Uri(u, l) => form("atomic-type", vec![form("uri", vec![Sx::Str(u)]), Sx::Str(l)]),
            Name::Prefix(q, l) if !q.is_empty() => form("atomic-type", vec![Sx::Str(q), Sx::Str(l)]),
            Name::Prefix(_, l) | Name::Local(l) => form("atomic-type", vec![Sx::Nil, Sx::Str(l)]),
        })
    }

    fn single_type(&self, st: &Node) -> R {
        let t = self.atomic_type(st.child(p::SimpleTypeName).unwrap())?;
        Ok(if self.has_token(st, "?") { form("single-type", vec![t, kw("optional")]) } else { form("single-type", vec![t]) })
    }

    fn postfix_step(&mut self, q: &Node) -> R {
        if q.prod == p::Predicate {
            self.transform(q)
        } else if q.prod == p::ArgumentList {
            let mut v = vec![kw("dynamic-call")];
            v.extend(self.argument_list_ir(q, false)?);
            Ok(Sx::List(v))
        } else if q.prod == p::Lookup {
            Ok(form("lookup-op", vec![self.key_specifier(q.child(p::KeySpecifier).unwrap())?]))
        } else {
            self.unsupported(q)
        }
    }

    fn key_specifier(&mut self, k: &Node) -> R {
        if let Some(nc) = k.child(p::NCName) {
            Ok(Sx::Str(self.op_text(nc)))
        } else if let Some(i) = k.child(p::IntegerLiteral) {
            self.integer_value(i)
        } else if let Some(pe) = k.child(p::ParenthesizedExpr) {
            Ok(form("paren", vec![self.transform(pe)?]))
        } else if let Some(x) = self.lookup_literal_key(k)? {
            Ok(x)
        } else {
            Ok(Sx::Star)
        }
    }

    fn typeswitch_binding(&self, clause: &Node) -> Result<Option<Sx>, ReadError> {
        match clause.child(p::VarName) {
            Some(v) => Ok(Some(self.var_symbol(v)?)),
            None => Ok(None),
        }
    }

    // ---------------------------------------------------------------
    // FLWOR

    fn flwor_clauses(&mut self, clause: &Node) -> Result<Vec<Sx>, ReadError> {
        let mut c = clause;
        while c.prod == p::InitialClause || c.prod == p::IntermediateClause {
            c = Self::subs(c)[0];
        }
        let pr = c.prod;
        if pr == p::ForClause {
            Self::subs(c).into_iter().map(|b| self.for_binding(b)).collect()
        } else if pr == p::LetClause {
            let mut out = Vec::new();
            for b in Self::subs(c) {
                out.extend(self.let_binding_clauses(b)?);
            }
            Ok(out)
        } else if pr == super::grammar40::p::WhileClause {
            Ok(vec![form("while", vec![self.transform(c.child(p::ExprSingle).unwrap())?])])
        } else if pr == super::grammar40::p::TraceClause {
            Ok(vec![form("trace", vec![self.transform(c.child(p::ExprSingle).unwrap())?])])
        } else if pr == p::WhereClause {
            Ok(vec![form("where", vec![self.transform(c.child(p::ExprSingle).unwrap())?])])
        } else if pr == p::WindowClause {
            Ok(vec![self.transform(c)?])
        } else if pr == p::CountClause {
            Ok(vec![form("count", vec![self.var_symbol(c.child(p::VarName).unwrap())?])])
        } else if pr == p::GroupByClause {
            self.group_by(c)
        } else if pr == p::OrderByClause {
            let mut v = vec![kw("order-by")];
            for spec in c.child(p::OrderSpecList).unwrap().subs() {
                v.push(self.order_spec(spec)?);
            }
            Ok(vec![Sx::List(v)])
        } else if pr == p::ReturnClause {
            Ok(vec![form("return", vec![self.transform(c.child(p::ExprSingle).unwrap())?])])
        } else {
            self.unsupported(c)
        }
    }

    fn for_binding(&mut self, b: &Node) -> R {
        if let Some(x) = self.for_binding_40(b)? {
            return Ok(x);
        }
        let at = match b.child(p::PositionalVar) {
            Some(a) => Some(self.var_symbol(a.child(p::VarName).unwrap())?),
            None => None,
        };
        let expr = self.transform(b.child(p::ExprSingle).unwrap())?;
        let var = self.var_symbol(b.child(p::VarName).unwrap())?;
        if let Some(a) = &at {
            if same_variable(a, &var) {
                return err("XQST0089", "the positional variable has the name of the variable it is associated with");
            }
        }
        let mut v = vec![kw("for"), var, kw("in"), expr];
        if let Some(a) = at {
            v.push(kw("at"));
            v.push(a);
        }
        if let Some(td) = b.child(p::TypeDeclaration) {
            v.push(kw("type"));
            v.push(self.transform(td)?);
        }
        if b.child(p::AllowingEmpty).is_some() {
            v.push(kw("allowing-empty"));
            v.push(Sx::T);
        }
        Ok(Sx::List(v))
    }

    fn uri_literal_text(&self, n: &Node) -> Result<String, ReadError> {
        Ok(collapse_ws(&self.string_literal_value(&self.op_text(n))?))
    }

    fn group_by(&mut self, c: &Node) -> Result<Vec<Sx>, ReadError> {
        let mut lets = Vec::new();
        let mut keys = Vec::new();
        for spec in c.child(p::GroupingSpecList).unwrap().subs() {
            let var = self.var_symbol(spec.child(p::GroupingVariable).unwrap().child(p::VarName).unwrap())?;
            if let Some(e) = spec.child(p::ExprSingle) {
                let value = self.transform(e)?;
                lets.push(form("let", vec![var.clone(), kw("="), value]));
            }
            let ty = match spec.child(p::TypeDeclaration) {
                Some(t) => Some(self.transform(t)?),
                None => None,
            };
            let coll = match spec.child(p::URILiteral) {
                Some(u) => Some(self.uri_literal_text(u)?),
                None => None,
            };
            if ty.is_none() && coll.is_none() {
                keys.push(var);
            } else {
                let mut v = vec![var];
                if let Some(t) = ty {
                    v.push(kw("type"));
                    v.push(t);
                }
                if let Some(u) = coll {
                    v.push(kw("collation"));
                    v.push(Sx::Str(u));
                }
                keys.push(Sx::List(v));
            }
        }
        lets.push(form("group-by", keys));
        Ok(lets)
    }

    fn order_spec(&mut self, spec: &Node) -> R {
        let expr = self.transform(spec.child(p::ExprSingle).unwrap())?;
        let m = spec.child(p::OrderModifier);
        let toks = m.map(|m| self.tokens(m)).unwrap_or_default();
        let mut v = vec![expr, kw(if toks.iter().any(|t| t == "descending") { "desc" } else { "asc" })];
        if toks.iter().any(|t| t == "greatest") {
            v.push(kw("empty"));
            v.push(kw("greatest"));
        } else if toks.iter().any(|t| t == "least") {
            v.push(kw("empty"));
            v.push(kw("least"));
        }
        if let Some(u) = m.and_then(|m| m.child(p::URILiteral)) {
            v.push(kw("collation"));
            v.push(Sx::Str(self.uri_literal_text(u)?));
        }
        Ok(Sx::List(v))
    }

    fn window_clause(&mut self, w: &Node) -> R {
        let head = if w.prod == p::TumblingWindowClause { "tumbling-window" } else { "sliding-window" };
        // under 4.0 the window variable is a VarNameAndType
        let typed = w.child(super::grammar40::p::VarNameAndType);
        let holder: &Node = typed.map(|t| &**t).unwrap_or(w);
        let var = match typed {
            Some(t) => self.var_symbol(t.child(p::EQName).unwrap())?,
            None => self.var_symbol(w.child(p::VarName).unwrap())?,
        };
        let source = self.transform(w.child(p::ExprSingle).unwrap())?;
        let ty = match holder.child(p::TypeDeclaration) {
            Some(t) => Some(self.transform(t)?),
            None => None,
        };
        // an absent start condition is `start when true()' (4.0)
        let start = match w.child(p::WindowStartCondition) {
            Some(c) => self.window_condition(c, false)?,
            None => Some(Sx::List(vec![kw("when"), Self::window_condition_default()])),
        };
        let end = match w.child(p::WindowEndCondition) {
            Some(c) => self.window_condition(c, true)?,
            None => None,
        };
        // XQST0103: every variable of the clause distinct
        let mut names = vec![var.clone()];
        for spec in [&start, &end].into_iter().flatten() {
            for key in ["item", "at", "previous", "next"] {
                if let Some(nm) = spec.getf(0, key) {
                    names.push(nm.clone());
                }
            }
        }
        for (i, a) in names.iter().enumerate() {
            if names[i + 1..].iter().any(|b| same_variable(a, b)) {
                return err("XQST0103", "window clause binds a variable twice");
            }
        }
        let mut v = vec![kw(head), kw("var"), var, kw("in"), source];
        if let Some(t) = ty {
            v.push(kw("type"));
            v.push(t);
        }
        if let Some(s) = start {
            v.push(kw("start"));
            v.push(s);
        }
        if let Some(e) = end {
            v.push(kw("end"));
            v.push(e);
        }
        Ok(Sx::List(v))
    }

    fn window_condition(&mut self, c: &Node, end: bool) -> Result<Option<Sx>, ReadError> {
        let mut v = Vec::new();
        if let Some(vars) = c.child(p::WindowVars) {
            if let Some(x) = vars.child(p::CurrentItem) {
                v.push(kw("item"));
                v.push(self.var_symbol(x)?);
            }
            if let Some(a) = vars.child(p::PositionalVar) {
                v.push(kw("at"));
                v.push(self.var_symbol(a.child(p::VarName).unwrap())?);
            }
            if let Some(x) = vars.child(p::PreviousItem) {
                v.push(kw("previous"));
                v.push(self.var_symbol(x)?);
            }
            if let Some(x) = vars.child(p::NextItem) {
                v.push(kw("next"));
                v.push(self.var_symbol(x)?);
            }
        }
        // under 4.0 `when EXPR' is optional (WINDOW-CONDITION-DEFAULT)
        let when = match c.child(p::ExprSingle) {
            Some(e) => self.transform(e)?,
            None => Self::window_condition_default(),
        };
        v.push(kw("when"));
        v.push(when);
        if end && self.has_token(c, "only") {
            v.push(kw("only"));
            v.push(Sx::T);
        }
        Ok(Some(Sx::List(v)))
    }

    // ---------------------------------------------------------------
    // direct constructors

    fn dir_element(&mut self, n: &Node) -> R {
        let qn = n.children(p::QName);
        let name = self.op_text(qn[0]);
        if let Some(end) = qn.get(1) {
            if self.op_text(end) != name {
                return err("XQST0118", format!("end tag </{}> does not match start tag <{name}>", self.op_text(end)));
            }
        }
        let saved = self.ns.clone();
        let (attrs, namespaces) = self.dir_attributes(n.child(p::DirAttributeList))?;
        let mut scope: Vec<(String, String)> = namespaces.iter().filter(|(p, _)| !p.is_empty()).cloned().collect();
        scope.extend(saved.iter().cloned());
        self.ns = scope;
        let content = self.dir_content(&n.children(p::DirElemContent));
        self.ns = saved;
        let content = content?;
        let nss: Vec<Sx> = namespaces.into_iter().map(|(p, u)| Sx::pair(Sx::Str(p), Sx::Str(u))).collect();
        Ok(element_constructor(Sx::Str(name), None, nss, attrs, content))
    }

    fn dir_attributes(&mut self, list: Option<&N>) -> Result<(Vec<Sx>, Vec<(String, String)>), ReadError> {
        let Some(list) = list else { return Ok((Vec::new(), Vec::new())) };
        let pairs: Vec<(String, &N)> = list.children(p::QName).into_iter().zip(list.children(p::DirAttributeValue)).map(|(q, v)| (self.op_text(q), v)).collect();
        let mut namespaces = Vec::new();
        for (name, v) in &pairs {
            if let Some(prefix) = ns_decl_prefix(name) {
                let parts = self.dir_attribute_value(v)?;
                let mut uri = String::new();
                for part in parts {
                    match part {
                        Sx::Str(s) => uri.push_str(&s),
                        _ => return err("XQST0022", format!("namespace declaration attribute {name} contains an enclosed expression")),
                    }
                }
                namespaces.push((prefix, uri));
            }
        }
        let saved = self.ns.clone();
        let mut scope: Vec<(String, String)> = namespaces.iter().filter(|(p, _)| !p.is_empty()).cloned().collect();
        scope.extend(saved.iter().cloned());
        self.ns = scope;
        let mut attrs = Vec::new();
        let mut result = Ok(());
        for (name, v) in &pairs {
            if ns_decl_prefix(name).is_none() {
                match self.dir_attribute_value(v) {
                    Ok(parts) => attrs.push(attribute_constructor(Sx::Str(name.clone()), None, attribute_value_expression(parts))),
                    Err(e) => {
                        result = Err(e);
                        break;
                    }
                }
            }
        }
        self.ns = saved;
        result?;
        Ok((attrs, namespaces))
    }

    /// DIR-ATTRIBUTE-VALUE: strings for literal text, IR for each enclosed
    /// expression.
    fn dir_attribute_value(&mut self, v: &Node) -> Result<Vec<Sx>, ReadError> {
        let mut parts = Vec::new();
        let mut run = String::new();
        let mut after_cr = false;
        for c in Self::subs(v) {
            let common = c.child(p::CommonContent).cloned();
            let escape = c.prod == p::EscapeQuot || c.prod == p::EscapeApos;
            let text: Vec<char> = self.src[c.start..c.end].to_vec();
            let mark = if common.is_some() || escape { text.iter().position(|ch| "{}&\"'".contains(*ch)).unwrap_or(text.len()) } else { text.len() };
            for ch in &text[..mark] {
                if !(after_cr && *ch == '\n') {
                    run.push(if matches!(ch, '\t' | '\n' | '\r') { ' ' } else { *ch });
                }
                after_cr = *ch == '\r';
            }
            if escape {
                after_cr = false;
                run.push(text[mark]);
            } else if let Some(cc) = common {
                after_cr = false;
                match self.common_content_part(&cc)? {
                    Sx::Str(s) => run.push_str(&s),
                    part => {
                        if !run.is_empty() {
                            parts.push(Sx::Str(std::mem::take(&mut run)));
                        }
                        parts.push(part);
                    }
                }
            }
        }
        if !run.is_empty() {
            parts.push(Sx::Str(run));
        }
        Ok(parts)
    }

    fn common_content_part(&mut self, common: &Node) -> R {
        if let Some(e) = common.child(p::EnclosedExpr) {
            return self.transform(e);
        }
        if let Some(r) = common.child(p::PredefinedEntityRef).or_else(|| common.child(p::CharRef)) {
            return Ok(Sx::Str(self.expand_entity(&self.op_text(r))?));
        }
        let t = self.text(common);
        Ok(Sx::Str(t.chars().find(|c| *c == '{' || *c == '}').map(|c| c.to_string()).unwrap_or_default()))
    }

    fn dir_content(&mut self, nodes: &[&N]) -> Result<Vec<Sx>, ReadError> {
        let mut out = Vec::new();
        let mut text = String::new();
        let mut raw = String::new();
        let mut after_cdata = false;
        let preserve = self.boundary_preserve;
        let flush = |out: &mut Vec<Sx>, text: &mut String, raw: &mut String, after_cdata: &mut bool, before_cdata: bool| {
            if !text.is_empty() {
                let boundary = !(before_cdata || *after_cdata) && !raw.contains('&') && text.chars().all(is_xml_space);
                if preserve || !boundary {
                    out.push(form("literal", vec![Sx::Str(text.clone())]));
                }
            }
            text.clear();
            raw.clear();
            *after_cdata = false;
        };
        for c in nodes {
            if let Some(common) = c.child(p::CommonContent) {
                let whole = self.text(c);
                let mark = whole.chars().position(|ch| "{}&".contains(ch)).unwrap_or(0);
                let before: String = whole.chars().take(mark).collect();
                let rest: String = whole.chars().skip(mark).collect();
                if mark > 0 {
                    text.push_str(&before);
                    raw.push_str(&before);
                }
                let common = common.clone();
                match self.common_content_part(&common)? {
                    Sx::Str(s) => {
                        text.push_str(&s);
                        raw.push_str(&rest);
                    }
                    // an EnclosedExpr's IR: an element constructor there
                    // is marked, its element a copy (cl plan-0649), unlike
                    // the nested one below
                    part => {
                        flush(&mut out, &mut text, &mut raw, &mut after_cdata, false);
                        out.push(part.enclosed_content_item());
                    }
                }
            } else if let Some(dc) = c.child(p::DirectConstructor) {
                flush(&mut out, &mut text, &mut raw, &mut after_cdata, false);
                let dc = dc.clone();
                out.push(self.transform(&dc)?);
            } else if let Some(cd) = c.child(p::CDataSection) {
                flush(&mut out, &mut text, &mut raw, &mut after_cdata, true);
                let s = match cd.child(p::CDataSectionContents) {
                    Some(x) => self.text(x),
                    None => String::new(),
                };
                out.push(form("text", vec![form("literal", vec![Sx::Str(s)])]));
                after_cdata = true;
            } else {
                let t = self.text(c);
                text.push_str(&t);
                raw.push_str(&t);
            }
        }
        flush(&mut out, &mut text, &mut raw, &mut after_cdata, false);
        Ok(out)
    }

    /// COMPUTED-NAME-IR: (NAME, NAMESPACE).
    fn computed_name(&mut self, n: &Node) -> Result<(Sx, Option<String>), ReadError> {
        // under 4.0 the draft's CompNodeName (COMPUTED-NODE-NAME-NODES)
        if let Some((name, expr)) = self.computed_name_nodes(n, super::grammar40::p::CompNodeName, super::grammar40::p::QNameLiteral, super::grammar40::p::UnreservedName, p::EQName)? {
            if let Some(e) = name {
                return Ok(match self.eqname_parts(e)? {
                    Name::Uri(u, l) => (Sx::Str(l), Some(u)),
                    Name::Prefix(q, l) if !q.is_empty() => (Sx::Str(format!("{q}:{l}")), None),
                    Name::Prefix(_, l) | Name::Local(l) => (Sx::Str(l), None),
                });
            }
            return Ok((self.transform(expr.unwrap())?, None));
        }
        if let Some(e) = n.child(p::EQName) {
            return Ok(match self.eqname_parts(e)? {
                Name::Uri(u, l) => (Sx::Str(l), Some(u)),
                Name::Prefix(q, l) if !q.is_empty() => (Sx::Str(format!("{q}:{l}")), None),
                Name::Prefix(_, l) | Name::Local(l) => (Sx::Str(l), None),
            });
        }
        Ok((self.transform(n.child(p::Expr).unwrap())?, None))
    }

    fn pragma_name(&self, pr: &Node) -> R {
        let e = pr.child(p::EQName).unwrap();
        if self.op_text(e).contains("(:") {
            return err("XPST0003", "an EQName directly after the pragma's whitespace (a pragma holds no comment)");
        }
        Ok(Sx::Str(match self.eqname_parts(e)? {
            Name::Uri(u, l) => format!("Q{{{u}}}{l}"),
            Name::Prefix(q, l) if !q.is_empty() => format!("{q}:{l}"),
            Name::Prefix(_, l) | Name::Local(l) => l,
        }))
    }

    fn catch_name_test(&self, t: &Node) -> R {
        match t.child(p::Wildcard) {
            None => Ok(match self.eqname_parts(t.child(p::EQName).unwrap())? {
                Name::Local(l) => form("qname-pattern", vec![Sx::Nil, Sx::Str(l)]),
                Name::Prefix(q, l) => form("qname-pattern", vec![Sx::Str(q), Sx::Str(l)]),
                Name::Uri(u, l) => form("qname-pattern", vec![form("uri", vec![Sx::Str(u)]), Sx::Str(l)]),
            }),
            Some(w) => {
                let nc = w.child(p::NCName);
                if let Some(b) = w.child(p::BracedURILiteral) {
                    Ok(form("qname-pattern", vec![form("uri", vec![Sx::Str(self.braced_uri_value(b)?)]), kw("any")]))
                } else if nc.is_some() && self.has_token(w, "*:") {
                    Ok(form("qname-pattern", vec![kw("any"), Sx::Str(self.op_text(nc.unwrap()))]))
                } else if let Some(nc) = nc {
                    Ok(form("qname-pattern", vec![Sx::Str(self.op_text(nc)), kw("any")]))
                } else {
                    Ok(kw("wildcard"))
                }
            }
        }
    }
}

/// +AXIS-IR+: XPath 3.1's thirteen axes, and the draft's four -or-self axes
/// and `item', which ForwardAxis offers under 4.0 only
/// ([`notes::AXES_40`], cl plan-0347).
const AXIS_NAMES: &[&str] = &[
    "child", "descendant", "attribute", "self", "descendant-or-self", "following-sibling", "following", "namespace", "parent", "ancestor", "preceding-sibling", "preceding", "ancestor-or-self",
    "following-or-self", "following-sibling-or-self", "preceding-or-self", "preceding-sibling-or-self", "item",
];

/// +OR-SELF-AXES+: (AXIS BASE REVERSE).
const OR_SELF_AXES: &[(&str, &str, bool)] = &[
    ("following-or-self", "following", false),
    ("following-sibling-or-self", "following-sibling", false),
    ("preceding-or-self", "preceding", true),
    ("preceding-sibling-or-self", "preceding-sibling", true),
];

/// +REVERSE-AXES+.
const REVERSE_AXES: &[&str] = &["parent", "ancestor", "preceding-sibling", "preceding", "ancestor-or-self"];

/// PARSER:AXIS-STEP-FORM over STEP, (AXIS TEST PREDICATE…): on one of the
/// four -or-self axes the expression the axis is defined as (spec:xpath-40#axes
/// “Axes”: `the origin, together with the contents of' its base axis) —
/// (:union (:self TEST) (BASE TEST)), its predicates on the union, and on a
/// reverse axis fn:reverse(UNION)[P…]/. (spec:xpath-40#id-predicate
/// “Predicates within Steps”); with a 4.0 UnionNodeTest (:union-test T…),
/// one step per member, unioned the same way (cl plan-0353); any other
/// step itself. Since cl plan-0347.
fn axis_step_form(step: Sx) -> Sx {
    let entry = step.head().and_then(|h| OR_SELF_AXES.iter().find(|(a, ..)| *a == h));
    let it = step.items();
    let union_test = it.get(1).and_then(Sx::head) == Some("union-test");
    if entry.is_none() && !union_test {
        return step;
    }
    let Some(axis) = step.head().and_then(|h| AXIS_NAMES.iter().find(|a| **a == h)) else { return step };
    let (test, preds) = (it[1].clone(), it[2..].to_vec());
    let tests = if union_test { test.items()[1..].to_vec() } else { vec![test] };
    let (base, reverse) = match entry {
        Some((_, base, reverse)) => (*base, *reverse),
        None => (*axis, REVERSE_AXES.contains(axis)),
    };
    let mut steps = Vec::new();
    for m in tests {
        if entry.is_some() {
            steps.push(form("self", vec![m.clone()]));
        }
        steps.push(form(base, vec![m]));
    }
    if steps.len() == 1 {
        let mut v = steps.pop().unwrap().items().to_vec();
        v.extend(preds);
        return Sx::List(v);
    }
    let mut it = steps.into_iter();
    let first = it.next().unwrap();
    let nodes = it.fold(first, |l, r| form("union", vec![l, r]));
    if preds.is_empty() {
        nodes
    } else if !reverse {
        postfix_chain(nodes, preds)
    } else {
        let reversed = form("call", vec![form("qfunc", vec![form("uri", vec![Sx::str(FN_URI)]), Sx::str("reverse")]), nodes]);
        path_form(postfix_chain(reversed, preds), vec![form("context-item", vec![])])
    }
}

/// XPATH-READ-VALUE's decimal, as RATIONAL->DECIMAL-STRING writes it: the
/// exact value by long division, which stops at MAX-DIGITS, 40 digits after
/// the point (`a guard, not an expectation').
pub fn decimal_value(text: &str) -> Sx {
    let (int, frac) = text.split_once('.').unwrap_or((text, ""));
    let int = int.trim_start_matches('0');
    let frac = frac.trim_end_matches('0');
    let frac = if frac.len() > 40 { &frac[..40] } else { frac };
    let int = if int.is_empty() { "0" } else { int };
    let scale = text.split_once('.').map_or(0, |(_, f)| f.len());
    Sx::Dec(if frac.is_empty() { int.to_string() } else { format!("{int}.{frac}") }, scale)
}

/// SEQUENCE-MEMBERS.
pub fn sequence_members(ir: Sx) -> Vec<Sx> {
    match ir {
        Sx::List(v) if v.first() == Some(&Sx::Kw("sequence")) => v.into_iter().skip(1).collect(),
        other => vec![other],
    }
}

/// PATH-FORM.
pub fn path_form(left: Sx, steps: Vec<Sx>) -> Sx {
    let mut v = vec![Sx::Kw("path")];
    match left {
        Sx::List(l) if l.first() == Some(&Sx::Kw("path")) => v.extend(l.into_iter().skip(1)),
        other => v.push(other),
    }
    v.extend(steps);
    Sx::List(v)
}

/// POSTFIX-CHAIN.
pub fn postfix_chain(base: Sx, postfixes: Vec<Sx>) -> Sx {
    match base {
        Sx::List(mut v) if v.first() == Some(&Sx::Kw("filter")) => {
            v.extend(postfixes);
            Sx::List(v)
        }
        other => {
            let mut v = vec![Sx::Kw("filter"), other];
            v.extend(postfixes);
            Sx::List(v)
        }
    }
}

fn same_variable(a: &Sx, b: &Sx) -> bool {
    a == b
}

/// CANONICAL-FLWOR.
pub fn canonical_flwor(clauses: Vec<Sx>) -> Sx {
    // (:for V :in E) and (:let V := E), nothing after — or (:for V :in E
    // :over O [:value V2]), XQuery 4.0's for member / key / value
    let over_keys = |c: &Sx| {
        let items = c.items();
        items.len() > 4 && items[2..].chunks(2).any(|k| k[0] == Sx::Kw("over")) && items[2..].chunks(2).all(|k| matches!(k[0], Sx::Kw("in" | "over" | "value")))
    };
    let plain = |c: &Sx| match c.head() {
        Some("for") => c.items().len() == 4 || over_keys(c),
        Some("let") => c.items().len() == 4,
        Some("return") => c.items().len() == 2,
        _ => false,
    };
    let returns = clauses.iter().filter(|c| c.head() == Some("return")).count();
    if !clauses.is_empty() && clauses.iter().all(plain) && clauses.last().unwrap().head() == Some("return") && returns == 1 {
        fn build(cs: &[Sx]) -> Sx {
            let head = cs[0].head().unwrap();
            if head == "return" {
                return cs[0].items()[1].clone();
            }
            let run = cs.iter().take_while(|c| c.head() == Some(head)).count();
            // the in-clause through its owner: PARSER:FOR-BINDING-40 carries
            // :over [:value], BINDING-FORM the rest
            let bindings = cs[..run]
                .iter()
                .map(|c| {
                    let mut v = vec![c.items()[1].clone(), c.items()[3].clone()];
                    v.extend(c.items()[4..].iter().cloned());
                    Sx::form("binding", v)
                })
                .collect();
            Sx::List(vec![Sx::Kw(if head == "for" { "for" } else { "let" }), Sx::List(bindings), build(&cs[run..])])
        }
        build(&clauses)
    } else {
        let mut v = vec![Sx::Kw("flwor")];
        v.extend(clauses);
        Sx::List(v)
    }
}

/// STRING-PARTS-EXPRESSION.
pub fn string_parts_expression(parts: Vec<Option<Sx>>) -> Sx {
    let mut strings = Vec::new();
    for part in parts.into_iter().flatten() {
        match part {
            Sx::Str(s) => {
                if !s.is_empty() {
                    strings.push(Sx::form("literal", vec![Sx::Str(s)]));
                }
            }
            other => strings.push(Sx::form(
                "call",
                vec![Sx::form("qfunc", vec![Sx::form("uri", vec![Sx::str(FN_URI)]), Sx::str("string-join")]), other, Sx::form("literal", vec![Sx::str(" ")])],
            )),
        }
    }
    let mut it = strings.into_iter();
    match it.next() {
        None => Sx::form("literal", vec![Sx::str("")]),
        Some(first) => it.fold(first, |a, b| Sx::form("string-concat", vec![a, b])),
    }
}

/// ATTRIBUTE-VALUE-EXPRESSION.
pub fn attribute_value_expression(parts: Vec<Sx>) -> Sx {
    let mut merged: Vec<Sx> = Vec::new();
    for part in parts {
        let part = match part {
            Sx::List(ref v) if v.len() == 2 && v[0] == Sx::Kw("literal") && matches!(v[1], Sx::Str(_)) => v[1].clone(),
            Sx::List(ref v) if v.len() == 1 && v[0] == Sx::Kw("sequence") => continue,
            other => other,
        };
        match (&part, merged.last_mut()) {
            (Sx::Str(s), Some(Sx::Str(last))) => last.push_str(s),
            _ => merged.push(part),
        }
    }
    string_parts_expression(merged.into_iter().map(Some).collect())
}

pub fn element_constructor(name: Sx, namespace: Option<String>, namespaces: Vec<Sx>, attrs: Vec<Sx>, content: Vec<Sx>) -> Sx {
    let mut v = vec![Sx::Kw("element"), Sx::Kw("name"), name];
    if let Some(ns) = namespace {
        v.push(Sx::Kw("namespace"));
        v.push(Sx::Str(ns));
    }
    if !namespaces.is_empty() {
        v.push(Sx::Kw("namespaces"));
        v.push(Sx::List(namespaces));
    }
    v.push(Sx::Kw("attrs"));
    v.push(Sx::list(attrs));
    v.push(Sx::Kw("content"));
    v.push(Sx::list(content));
    Sx::List(v)
}

pub fn attribute_constructor(name: Sx, namespace: Option<String>, value: Sx) -> Sx {
    let mut v = vec![Sx::Kw("attribute"), Sx::Kw("name"), name];
    if let Some(ns) = namespace {
        v.push(Sx::Kw("namespace"));
        v.push(Sx::Str(ns));
    }
    v.push(Sx::Kw("value"));
    v.push(value);
    Sx::List(v)
}

pub fn pi_constructor(target: Sx, data: Sx) -> Sx {
    let data = if data == Sx::form("literal", vec![Sx::str("")]) { Sx::form("sequence", vec![]) } else { data };
    Sx::form("pi", vec![Sx::Kw("target"), target, Sx::Kw("data"), data])
}

fn ns_decl_prefix(name: &str) -> Option<String> {
    if name == "xmlns" {
        Some(String::new())
    } else {
        name.strip_prefix("xmlns:").filter(|s| !s.is_empty()).map(str::to_string)
    }
}

/// UPDATING-ASSERTION-ADMITS (cl plan-0573): the functions a function test
/// whose assertions are ANNOTATIONS (each `((URI . LOCAL) VALUE …)')
/// admits, by XQUF 3.0 §2.3.2 Testing for an Updating Function's table —
/// `simple' for %simple, `%updating("prohibited")' or no updating function
/// assertion (`A FunctionTest without an updating function assertion only
/// matches simple functions'); `both' for %updating or
/// `%updating("allowed")', and for an argument the table does not name;
/// `updating' for `%updating("required")' — read from the first.
pub fn updating_admits(annotations: &[Sx]) -> &'static str {
    let first = annotations.iter().find(|a| matches!(a.items().first(), Some(Sx::Pair(u, l)) if **u == Sx::str(XQUERY_NS) && (**l == Sx::str("updating") || **l == Sx::str("simple"))));
    let Some(a) = first else { return "simple" };
    if matches!(a.items().first(), Some(Sx::Pair(_, l)) if **l == Sx::str("simple")) {
        return "simple";
    }
    match a.items().get(1) {
        Some(v) if v.head() == Some("literal") => match v.items().get(1) {
            Some(Sx::Str(s)) if s == "prohibited" => "simple",
            Some(Sx::Str(s)) if s == "required" => "updating",
            _ => "both",
        },
        _ => "both",
    }
}

/// REFUSE-ANNOTATIONS.
pub fn refuse_annotations(kind: &str, names: &[(String, String)]) -> Result<(), ReadError> {
    let mut visibility = 0;
    for (uri, local) in names {
        if uri == XQUERY_NS && (local == "updating" || local == "simple") {
            // the facility's annotations (XQUF 3.0 §2.3.1), which XQuery
            // 3.1 §4.15 would refuse XQST0045 as reserved: read since cl
            // plan-0573 (refused by name since cl plan-0490); XUST0032 and
            // XUST0033 are the category walker's, as CL's static.lisp
            continue;
        }
        if uri == XQUERY_NS && (local == "public" || local == "private") {
            if kind == "inline-function" {
                return err("XQST0125", format!("an inline function expression is annotated %{local}"));
            }
            visibility += 1;
        } else if RESERVED_NAMESPACES.contains(&uri.as_str()) {
            return err("XQST0045", format!("the annotation %Q{{{uri}}}{local} is in a reserved namespace"));
        }
    }
    if visibility > 1 {
        match kind {
            "variable" => return err("XQST0116", "a variable declaration carries more than one %public or %private annotation"),
            "function" => return err("XQST0106", "a function declaration carries more than one %public or %private annotation"),
            _ => {}
        }
    }
    Ok(())
}

pub fn production_name(i: u16) -> &'static str {
    super::grammar_xpath40::KEY_NAMES[i as usize]
}
