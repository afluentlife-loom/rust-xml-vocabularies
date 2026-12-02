//! src/parser/grammar.lisp's productions and actions, read by recursive
//! descent over the fixup lexer's tokens: one function a precedence level
//! (operators.lisp's *BINARY-OPERATOR-LEVELS*, loosest first), each
//! building the IR the production's action builds. The shared owners the
//! port already has (PATH-FORM, POSTFIX-CHAIN, SEQUENCE-MEMBERS) are
//! xquery-parser's; the rest are here, under their Lisp names.
//!
//! XPath 4.0's productions are refused (XPST0003) where the 3.1 grammar
//! has no rule for them, as REQUIRE-XPATH-40 refuses them under 3.1 —
//! under every generation, but for those the parser reads under 4.0: a
//! call of `empty-sequence' and the computed text and comment
//! constructors (cl plan-0230's B7 and N1); the item axis, and the
//! enumeration, record, JNode and XNode types (cl plan-0321); focus
//! functions, keyless map entries, keyword arguments, the other computed
//! constructors, QName literals, the -or-self axes, union and dynamic node
//! tests, radix literals, an arrow to a function item and a map type keyed
//! by an item type (cl plan-0325).

use crate::lex::{TemplatePart, Tok, V};
use crate::{Generation, ParseError};
use xquery_parser::actions::{collapse_ws, let_destructuring, otherwise_form, path_form, postfix_chain, sequence_members, string_parts_expression};
use xquery_parser::sx::Sx;

type R = Result<Sx, ParseError>;

fn kw(k: &'static str) -> Sx {
    Sx::Kw(k)
}

fn form(k: &'static str, args: Vec<Sx>) -> Sx {
    Sx::form(k, args)
}

/// The descent's depth limit: nesting past it is refused rather than
/// overflowing the caller's stack (a LALR parser has no such limit; see
/// the crate's documentation).
pub const MAX_DEPTH: usize = 1000;

/// The descent's depth limit on a page (cl plan-0559): where the host
/// bounds the descent (xdm::host::descent_bound — the JavaScript host,
/// whose stack is a page's main thread's, V8's own and about 1 MB), nesting
/// past this is refused as past [`MAX_DEPTH`] is. Measured on node's
/// default main-thread stack, wasm32-unknown-unknown: `abs(abs(…))' read
/// and evaluated there overflows past 435 (a release build under V8's
/// optimising tier, the least of the shapes measured); this limit leaves
/// a fifth of that.
pub const PAGE_MAX_DEPTH: usize = 350;

/// The limit in force: [`PAGE_MAX_DEPTH`] where the host bounds the
/// descent, [`MAX_DEPTH`] where the descent has a stack of its own.
pub fn max_depth() -> usize {
    if xquery_parser::host::descent_bound().is_some() {
        PAGE_MAX_DEPTH
    } else {
        MAX_DEPTH
    }
}

pub struct Parser {
    toks: Vec<Tok>,
    i: usize,
    end: usize,
    depth: usize,
    limit: usize,
    gen: Generation,
}

/// The tokens a StepExpr can begin with (after a leading `/').
const STEP_START: &[&str] = &[
    "axis-name",
    "@",
    "..",
    "node",
    "text",
    "comment",
    "processing-instruction",
    "document-node",
    "element",
    "attribute",
    "schema-element",
    "schema-attribute",
    "namespace-node",
    "qname",
    "cl-qualified",
    "ncname",
    "ns-name",
    "wildcard-local",
    "uri-qualified-name",
    "uri-namespace",
    "star",
    "mod",
    "div",
    "and",
    "or",
    "to",
    "is",
    "in",
    "eq",
    "ne",
    "lt",
    "le",
    "gt",
    "ge",
    "let",
    "if",
    "for",
    "some",
    "every",
    "literal",
    "number",
    "radix-number",
    "qname-literal",
    "variable",
    ".",
    "(",
    "function-name",
    "map-kw",
    "empty-sequence",
    "text-kw",
    "comment-kw",
    "document-kw",
    "element-kw",
    "attribute-kw",
    "namespace-kw",
    "pi-kw",
    "jnode-kw",
    "xnode-kw",
    "[",
    "array-kw",
    "function-kw",
    "?",
    "{",
];

/// OPERATOR-AS-NCNAME: the keyword tokens a name test reads as names.
const OPERATOR_AS_NCNAME: &[&str] = &["mod", "div", "and", "or", "to", "is", "in", "eq", "ne", "lt", "le", "gt", "ge", "let", "if", "for", "some", "every"];

/// +REVERSE-AXES+: XPath 3.1's reverse axes, as the IR names them.
const REVERSE_AXES: &[&str] = &["parent", "ancestor", "ancestor-or-self", "preceding", "preceding-sibling"];

const FN_URI: &str = "http://www.w3.org/2005/xpath-functions";

/// +IMPLICIT-VARIABLE+: the variable a focus function binds, in a
/// namespace no expression declares.
const IMPLICIT_VARIABLE: &str = "Q{urn:cl-xml-vocabularies:implicit}value";

const KIND_TESTS: &[&str] = &["node", "text", "comment", "processing-instruction", "document-node", "element", "attribute", "schema-element", "schema-attribute", "namespace-node"];

impl Parser {
    pub fn new(toks: Vec<Tok>, end: usize, gen: Generation) -> Parser {
        Parser { toks, i: 0, end, depth: 0, limit: max_depth(), gen }
    }

    fn peek(&self) -> Option<&'static str> {
        self.toks.get(self.i).map(|t| t.t)
    }

    fn peek_at(&self, k: usize) -> Option<&'static str> {
        self.toks.get(self.i + k).map(|t| t.t)
    }

    fn at(&self, t: &str) -> bool {
        self.peek() == Some(t)
    }

    fn pos(&self) -> usize {
        self.toks.get(self.i).map_or(self.end, |t| t.pos)
    }

    fn fail<T>(&self) -> Result<T, ParseError> {
        Err(match self.toks.get(self.i) {
            Some(t) => ParseError::syntax(t.pos, format!("unexpected {} at position {}", t.t, t.pos)),
            None => ParseError::syntax(self.end, "unexpected end of the expression"),
        })
    }

    fn refuse_40<T>(&self, construct: &str) -> Result<T, ParseError> {
        Err(ParseError::syntax(self.pos(), format!("{construct} is XPath 4.0 syntax, and the language version in force is not 4.0")))
    }

    /// REQUIRE-XPATH-40: refused at AT unless the generation is 4.0.
    fn require_40(&self, at: usize, construct: &str) -> Result<(), ParseError> {
        if self.gen == Generation::Xpath40 {
            Ok(())
        } else {
            Err(ParseError::syntax(at, format!("{construct} is XPath 4.0 syntax, and the language version in force is not 4.0")))
        }
    }

    fn next(&mut self) -> Tok {
        let t = self.toks[self.i].clone();
        self.i += 1;
        t
    }

    fn expect(&mut self, t: &str) -> Result<Tok, ParseError> {
        if self.at(t) {
            Ok(self.next())
        } else {
            self.fail()
        }
    }

    fn eat(&mut self, t: &str) -> bool {
        if self.at(t) {
            self.i += 1;
            true
        } else {
            false
        }
    }

    fn enter(&mut self) -> Result<(), ParseError> {
        self.depth += 1;
        if self.depth > self.limit {
            return Err(ParseError::syntax(self.pos(), format!("the expression nests deeper than {}", self.limit)));
        }
        Ok(())
    }

    /// XPath ::= Expr, and nothing after it.
    pub fn xpath(&mut self) -> R {
        let e = self.expr()?;
        if self.i < self.toks.len() {
            return self.fail();
        }
        Ok(e)
    }

    /// Expr ::= ExprSingle ("," ExprSingle)*: each comma's sequence the
    /// members of both sides (SEQUENCE-MEMBERS).
    fn expr(&mut self) -> R {
        let mut a = self.expr_single()?;
        while self.eat(",") {
            let b = self.expr_single()?;
            let mut v = vec![kw("sequence")];
            v.extend(sequence_members(a));
            v.extend(sequence_members(b));
            a = Sx::List(v);
        }
        Ok(a)
    }

    fn expr_single(&mut self) -> R {
        self.enter()?;
        let r = self.expr_single_here();
        self.depth -= 1;
        r
    }

    fn expr_single_here(&mut self) -> R {
        match (self.peek(), self.peek_at(1)) {
            (Some("for"), Some("variable")) => self.for_expr(),
            (Some("for"), Some("ncname")) => self.refuse_40("a for member, for key or for value binding"),
            (Some("let"), Some("variable")) => self.let_expr(),
            (Some("let"), Some("$")) if self.gen != Generation::Xpath40 => self.refuse_40("a destructuring let binding"),
            (Some("let"), Some("$")) => self.let_expr(),
            (Some(q @ ("some" | "every")), Some("variable")) => self.quantified(q),
            (Some("if"), Some("(")) => self.if_expr(),
            _ => self.or_expr(),
        }
    }

    /// One `$v in E' (BINDING-FORM); a typed one, `$v as T in E', is 4.0's
    /// (TYPED-IN-BINDING: XPath 4.0's VarNameAndType, refused under 3.1),
    /// (:binding V E :type T) — which the wire writes as an untyped one, as
    /// the exporter's :binding clause does (group 4).
    fn in_binding(&mut self) -> R {
        let v = self.variable()?;
        let t = if self.at("as") {
            if self.gen != Generation::Xpath40 {
                return self.refuse_40("a type declaration on a for or quantifier binding");
            }
            self.next();
            Some(self.sequence_type()?)
        } else {
            None
        };
        self.expect("in")?;
        let e = self.expr_single()?;
        Ok(binding_form(v, e, t))
    }

    fn variable(&mut self) -> R {
        let t = self.expect("variable")?;
        match t.v {
            V::Sx(s) => Ok(s),
            _ => unreachable!("a variable token carries its name"),
        }
    }

    fn for_expr(&mut self) -> R {
        self.next();
        let mut bindings = vec![self.in_binding()?];
        while self.eat(",") {
            if self.at("ncname") {
                return self.refuse_40("a for member, for key or for value binding");
            }
            bindings.push(self.in_binding()?);
        }
        self.expect("return")?;
        let body = self.expr_single()?;
        Ok(form("for", vec![Sx::list(bindings), body]))
    }

    fn let_expr(&mut self) -> R {
        self.next();
        let mut bindings = Vec::new();
        loop {
            if self.at("$") {
                if self.gen != Generation::Xpath40 {
                    return self.refuse_40("a destructuring let binding");
                }
                bindings.extend(self.destructuring_binding()?);
                if !self.eat(",") {
                    break;
                }
                continue;
            }
            let v = self.variable()?;
            // LetValueBinding ::= VarNameAndType ":=" ExprSingle: a type
            // declaration under 4.0 alone (group 4)
            let t = if self.at("as") {
                if self.gen != Generation::Xpath40 {
                    return self.refuse_40("a type declaration on a let binding");
                }
                self.next();
                Some(self.sequence_type()?)
            } else {
                None
            };
            self.expect(":=")?;
            let e = self.expr_single()?;
            bindings.push(binding_form(v, e, t));
            if !self.eat(",") {
                break;
            }
        }
        self.expect("return")?;
        let body = self.expr_single()?;
        Ok(form("let", vec![Sx::list(bindings), body]))
    }

    /// DESTRUCTURING-LET-BINDINGS (group 5): `$( V, … )', `$[ V, … ]' or
    /// `${ V, … }', each V a VarNameAndType, an optional `as T', `:=' and
    /// the value — the in-clauses of the draft's expansion
    /// (PARSER:LET-DESTRUCTURING, xquery-parser's owner;
    /// spec:xpath-40#id-let-expressions “Let Expressions”).
    fn destructuring_binding(&mut self) -> Result<Vec<Sx>, ParseError> {
        self.expect("$")?;
        let (kind, close) = match self.peek() {
            Some("(") => ("sequence", ")"),
            Some("[") => ("array", "]"),
            Some("{") => ("map", "}"),
            _ => return self.fail(),
        };
        self.next();
        let mut vars = Vec::new();
        loop {
            let v = self.variable()?;
            let t = if self.eat("as") { Some(self.sequence_type()?) } else { None };
            let local = match &v {
                Sx::Var(_, l) => l.clone(),
                Sx::Str(s) => s.rsplit(':').next().unwrap_or(s).to_string(),
                _ => unreachable!("a variable token carries its name"),
            };
            vars.push((v, t, local));
            if !self.eat(",") {
                break;
            }
        }
        self.expect(close)?;
        let declared = if self.eat("as") { Some(self.sequence_type()?) } else { None };
        self.expect(":=")?;
        let e = self.expr_single()?;
        Ok(let_destructuring(kind, vars, declared, e).into_iter().map(|(v, e, t)| binding_form(v, e, t)).collect())
    }

    fn quantified(&mut self, q: &'static str) -> R {
        self.next();
        let mut bindings = vec![self.in_binding()?];
        while self.eat(",") {
            bindings.push(self.in_binding()?);
        }
        self.expect("satisfies")?;
        let body = self.expr_single()?;
        Ok(form(q, vec![Sx::list(bindings), body]))
    }

    fn if_expr(&mut self) -> R {
        self.next();
        self.expect("(")?;
        let c = self.expr()?;
        self.expect(")")?;
        if self.at("{") {
            return self.refuse_40("a conditional with a braced action");
        }
        self.expect("then")?;
        let t = self.expr_single()?;
        self.expect("else")?;
        let e = self.expr_single()?;
        Ok(form("if", vec![c, t, e]))
    }

    /// The binary operators by precedence climbing over
    /// operators.lisp's *BINARY-OPERATOR-LEVELS* (loosest first; the type
    /// operators, levels 10-13, are postfix: [`Parser::typed`]), each
    /// level left-associative but the comparisons and `to', which take one
    /// operator (the grammar's operands are the level below, so a second
    /// is a syntax error). One frame a nesting level, not one a precedence
    /// level.
    fn binary(&mut self, min: u8) -> R {
        let mut a = self.typed()?;
        let mut last: Option<u8> = None;
        while let Some((level, head)) = self.peek().and_then(binary_operator) {
            if level < min {
                break;
            }
            if last == Some(level) && matches!(level, 3 | 6) {
                return self.fail();
            }
            self.next();
            let b = self.binary(level + 1)?;
            // OTHERWISE-EXPRESSION: the let and the conditional it is
            a = if head == "otherwise" { otherwise_form(a, b) } else { form(head, vec![a, b]) };
            last = Some(level);
        }
        Ok(a)
    }

    fn or_expr(&mut self) -> R {
        self.binary(1)
    }

    /// The type operators, each at most once and in the grammar's nesting:
    /// InstanceofExpr ( TreatExpr ( CastableExpr ( CastExpr ( ArrowExpr )))).
    fn typed(&mut self) -> R {
        self.instance_of()
    }

    fn instance_of(&mut self) -> R {
        let a = self.treat()?;
        if self.eat("instance-of") {
            let t = self.sequence_type()?;
            return Ok(form("instance-of", vec![a, t]));
        }
        Ok(a)
    }

    fn treat(&mut self) -> R {
        let a = self.castable()?;
        if self.at("treat") && self.peek_at(1) == Some("as") {
            self.i += 2;
            let t = self.sequence_type()?;
            return Ok(form("treat", vec![a, t]));
        }
        Ok(a)
    }

    fn castable(&mut self) -> R {
        let a = self.cast()?;
        if self.at("castable") && self.peek_at(1) == Some("as") {
            self.i += 2;
            let t = self.single_type()?;
            return Ok(form("castable", vec![a, t]));
        }
        Ok(a)
    }

    fn cast(&mut self) -> R {
        let a = self.arrow()?;
        if self.at("->") {
            return self.refuse_40("the pipeline operator ->");
        }
        if self.at("cast") && self.peek_at(1) == Some("as") {
            self.i += 2;
            let t = self.single_type()?;
            return Ok(form("cast", vec![a, t]));
        }
        Ok(a)
    }

    /// ArrowExpr: `U => F(A…)' is F(U, A…) (ARROW-STATIC-CALL); `U =>
    /// $f(A…)' and `U => (E)(A…)' the dynamic call (ARROW-DYNAMIC-CALL).
    fn arrow(&mut self) -> R {
        let mut a = self.unary()?;
        loop {
            // `LEFT -> RIGHT' (PARSE:PIPELINE) at the arrow's level, left to
            // right: `1 -> . + 1' is `(1 -> .) + 1', the engine's reading
            // (cl plan-0341); refused but under 4.0, where CAST refuses it
            if self.gen == Generation::Xpath40 && self.eat("->") {
                let right = self.unary()?;
                a = form("pipeline", vec![a, right]);
                continue;
            }
            // `U =!> F(A…)' is `for $u in U return F($u, A…)'
            // (PARSE:MAPPING-ARROW, cl plan-0341), $u the implicit variable
            let mapping = self.at("=!>");
            if mapping {
                if self.gen != Generation::Xpath40 {
                    return self.refuse_40("the mapping arrow =!>");
                }
                self.next();
                let subject = a;
                a = form("variable", vec![Sx::str(IMPLICIT_VARIABLE)]);
                a = self.arrow_target(a)?;
                a = form("for", vec![Sx::List(vec![form("binding", vec![Sx::str(IMPLICIT_VARIABLE), subject])]), a]);
                continue;
            }
            if !self.eat("=>") {
                return Ok(a);
            }
            a = self.arrow_target(a)?;
        }
    }

    /// What follows `=>' or `=!>': the call SUBJECT is the first argument
    /// of — a function name's static call, a variable's or a parenthesized
    /// expression's dynamic call, or (4.0) a function item's.
    fn arrow_target(&mut self, a: Sx) -> R {
        Ok(match self.peek() {
            Some("function-name") => {
                let name = make_function_name(self.next());
                let args = self.dynamic_call_args(true)?;
                let mut v = vec![kw("call"), name, a];
                v.extend(args);
                Sx::List(v)
            }
            Some("variable") => {
                let f = form("variable", vec![self.variable()?]);
                self.arrow_dynamic(f, a)?
            }
            Some("(") => {
                self.next();
                let f = if self.eat(")") {
                    form("sequence", vec![])
                } else {
                    let e = self.expr()?;
                    self.expect(")")?;
                    e
                };
                self.arrow_dynamic(f, a)?
            }
            // arrow-function-item: a named function reference, an
            // inline function, a map or an array constructor, then a
            // dynamic call — 4.0's (cl plan-0325), a map constructor
            // without the map keyword among them since cl plan-0341
            Some("function-kw" | "map-kw" | "array-kw" | "[") => self.arrow_function_item(a)?,
            Some("ncname" | "qname" | "uri-qualified-name") if self.peek_at(1) == Some("#") => self.arrow_function_item(a)?,
            Some("{") if self.gen == Generation::Xpath40 => self.arrow_function_item(a)?,
            Some("{") => return self.refuse_40("an arrow to a function item, a map or an array"),
            _ => return self.fail(),
        })
    }

    /// `=>' arrow-function-item dynamic-call: the item (the primary it
    /// is) called with SUBJECT first (ARROW-DYNAMIC-CALL), refused but
    /// under 4.0.
    fn arrow_function_item(&mut self, subject: Sx) -> R {
        let at = self.pos();
        let f = self.primary()?;
        let call = self.arrow_dynamic(f, subject)?;
        self.require_40(at, "an arrow to a function item, a map or an array")?;
        Ok(call)
    }

    fn arrow_dynamic(&mut self, f: Sx, subject: Sx) -> R {
        let args = self.dynamic_call_args(false)?;
        let mut call = vec![kw("dynamic-call"), subject];
        call.extend(args);
        Ok(postfix_chain(f, vec![Sx::List(call)]))
    }

    /// `( arguments? )': a dynamic call's (placeholders allowed). KEYWORDS:
    /// a static call's, whose keyword arguments are 4.0's.
    fn dynamic_call_args(&mut self, keywords: bool) -> Result<Vec<Sx>, ParseError> {
        self.expect("(")?;
        let args = self.arguments(")", keywords)?;
        self.expect(")")?;
        Ok(args)
    }

    /// `arguments' up to CLOSE (not consumed): each an `argument'. Under
    /// KEYWORDS (a static call's) the positional arguments may be followed
    /// by keyword arguments.
    fn arguments(&mut self, close: &str, keywords: bool) -> Result<Vec<Sx>, ParseError> {
        let mut args = Vec::new();
        if self.at(close) {
            return Ok(args);
        }
        loop {
            if self.at("keyword-name") {
                return if keywords { self.keyword_arguments(args) } else { self.fail() };
            }
            args.push(self.argument()?);
            if !self.eat(",") {
                return Ok(args);
            }
        }
    }

    /// `argument': ExprSingle or the placeholder `?', which reduces only
    /// before `,', `)' or `]'.
    fn argument(&mut self) -> R {
        if self.at("?") && matches!(self.peek_at(1), Some("," | ")" | "]")) {
            self.next();
            return Ok(form("placeholder", vec![]));
        }
        self.expr_single()
    }

    /// KeywordArguments ::= (KeywordArgument ++ ","), after ARGS, the
    /// positional ones: each `NAME := argument' KEYWORD-ARGUMENT-40's
    /// (:keyword-argument NAME A), NAME the keyword as written (`p:l',
    /// `Q{U}l'), refused but under 4.0 (cl plan-0325).
    fn keyword_arguments(&mut self, mut args: Vec<Sx>) -> Result<Vec<Sx>, ParseError> {
        loop {
            let t = self.expect("keyword-name")?;
            let name = match t.v {
                V::Str(s) => s,
                V::Q(p, l) => format!("{p}:{l}"),
                V::U(u, l) => format!("Q{{{u}}}{l}"),
                _ => unreachable!("a keyword name carries its name"),
            };
            self.expect(":=")?;
            let a = self.argument()?;
            self.require_40(t.pos, "a keyword argument (name := value)")?;
            args.push(form("keyword-argument", vec![Sx::Str(name), a]));
            if !self.eat(",") {
                return Ok(args);
            }
        }
    }

    /// UnaryExpr: `-' and `+' each an operator node (:neg, :pos).
    fn unary(&mut self) -> R {
        if self.eat("-") {
            self.enter()?;
            let a = self.unary();
            self.depth -= 1;
            return Ok(form("neg", vec![a?]));
        }
        if self.eat("+") {
            self.enter()?;
            let a = self.unary();
            self.depth -= 1;
            return Ok(form("pos", vec![a?]));
        }
        self.simple_map()
    }

    fn simple_map(&mut self) -> R {
        let mut a = self.path_expr()?;
        while self.eat("!") {
            let b = self.path_expr()?;
            a = form("simple-map", vec![a, b]);
        }
        Ok(a)
    }

    /// PathExpr: `/' alone, `/' or `//' then a relative path, or a
    /// relative path; PATH-FORM splices the left operand only.
    fn path_expr(&mut self) -> R {
        let mut a = if self.at("/") {
            self.next();
            if !self.peek().is_some_and(|t| STEP_START.contains(&t)) {
                return Ok(path_form(form("root", vec![kw("node")]), vec![]));
            }
            let b = self.step()?;
            path_form(form("root", vec![kw("node")]), vec![b])
        } else if self.at("//") {
            self.next();
            let b = self.step()?;
            path_form(form("root", vec![kw("node")]), vec![form("descendant-or-self", vec![kw("node")]), b])
        } else {
            self.step()?
        };
        loop {
            if self.eat("/") {
                let b = self.step()?;
                a = path_form(a, vec![b]);
            } else if self.eat("//") {
                let b = self.step()?;
                a = path_form(a, vec![form("descendant-or-self", vec![kw("node")]), b]);
            } else {
                return Ok(a);
            }
        }
    }

    /// StepExpr ::= AxisStep | FilterExpr.
    fn step(&mut self) -> R {
        match self.peek() {
            Some("axis-name" | "@" | "..") => self.axis_step(),
            Some(t) if KIND_TESTS.contains(&t) => self.axis_step(),
            Some("jnode-kw" | "xnode-kw") => self.axis_step(),
            Some("cl-qualified" | "ns-name" | "wildcard-local" | "uri-namespace" | "star") => self.axis_step(),
            Some(t) if OPERATOR_AS_NCNAME.contains(&t) => self.axis_step(),
            Some("ncname" | "qname" | "uri-qualified-name") if self.peek_at(1) != Some("#") => self.axis_step(),
            _ => self.filter_expr(),
        }
    }

    /// AxisStep: (AXIS TEST PREDICATE…) through AXIS-STEP-FORM.
    fn axis_step(&mut self) -> R {
        let at = self.pos();
        let (axis, test) = match self.peek() {
            Some("axis-name") => {
                let name = match self.next().v {
                    V::Str(s) => s,
                    _ => unreachable!(),
                };
                let axis = axis_keyword(&name, self.gen).ok_or_else(|| ParseError::syntax(self.pos(), format!("{name} is not an axis name")))?;
                self.expect("::")?;
                (axis, self.forward_node_test()?)
            }
            Some("@") => {
                self.next();
                ("attribute", self.forward_node_test()?)
            }
            Some("..") => {
                self.next();
                ("parent", kw("node"))
            }
            _ => {
                let test = self.node_test()?;
                (default_axis(&test), test)
            }
        };
        let mut preds = Vec::new();
        while self.at("[") {
            preds.push(self.predicate()?);
        }
        self.axis_step_form(at, axis, test, preds)
    }

    /// The node test after an axis or `@': a NodeTest, or 4.0's union node
    /// test `(T | …)' (:union-test T …) and DYNAMIC-NODE-TEST `{E}'
    /// (:dynamic-node-test E), `{}' E (:sequence) (cl plan-0325).
    fn forward_node_test(&mut self) -> R {
        if self.eat("(") {
            let mut v = vec![kw("union-test"), self.node_test()?];
            while self.eat("|") {
                v.push(self.node_test()?);
            }
            self.expect(")")?;
            return Ok(Sx::List(v));
        }
        if self.at("{") {
            let at = self.next().pos;
            let e = if self.at("}") { form("sequence", vec![]) } else { self.expr()? };
            self.expect("}")?;
            self.require_40(at, "a dynamic node test")?;
            return Ok(form("dynamic-node-test", vec![e]));
        }
        self.node_test()
    }

    /// AXIS-STEP-FORM: (AXIS TEST PREDICATE…) on a 3.1 axis with a simple
    /// node test; on a -or-self axis, or with a union node test, the
    /// expression it is defined as — the union of a step a member (and of
    /// `self' for a -or-self axis), its predicates on the union, and under
    /// a predicate on a reverse axis fn:reverse(UNION)[P…]/. — each refused
    /// but under 4.0 (cl plan-0325).
    fn axis_step_form(&self, at: usize, axis: &'static str, test: Sx, preds: Vec<Sx>) -> R {
        let entry = crate::lex::or_self_axis(axis);
        let union = test.is_form("union-test");
        if entry.is_none() && !union {
            let mut v = vec![kw(axis), test];
            v.extend(preds);
            return Ok(Sx::List(v));
        }
        let tests = if union { test.items()[1..].to_vec() } else { vec![test] };
        let (base, reverse) = match entry {
            Some((_, base, reverse)) => (*base, *reverse),
            None => (axis, REVERSE_AXES.contains(&axis)),
        };
        let mut steps = Vec::new();
        for t in tests {
            if entry.is_some() {
                steps.push(form("self", vec![t.clone()]));
            }
            steps.push(form(base, vec![t]));
        }
        if entry.is_some() {
            self.require_40(at, &format!("the {axis} axis"))?;
        }
        if union {
            self.require_40(at, "a union node test")?;
        }
        if steps.len() == 1 {
            let mut v = steps.pop().unwrap().items().to_vec();
            v.extend(preds);
            return Ok(Sx::List(v));
        }
        let mut steps = steps.into_iter();
        let first = steps.next().unwrap();
        let nodes = steps.fold(first, |l, r| form("union", vec![l, r]));
        Ok(if preds.is_empty() {
            nodes
        } else if !reverse {
            postfix_chain(nodes, preds)
        } else {
            let reversed = form("call", vec![form("qfunc", vec![form("uri", vec![Sx::str(FN_URI)]), Sx::str("reverse")]), nodes]);
            path_form(postfix_chain(reversed, preds), vec![form("context-item", vec![])])
        })
    }

    fn predicate(&mut self) -> R {
        self.expect("[")?;
        let e = self.expr()?;
        self.expect("]")?;
        Ok(e)
    }

    /// NodeTest ::= KindTest | NameTest, and under 4.0 the JNode and XNode
    /// types (the engine's node-test rule; the lexer makes their keywords
    /// under 4.0 only).
    fn node_test(&mut self) -> R {
        match self.peek() {
            Some(t) if KIND_TESTS.contains(&t) => self.kind_test(),
            Some("jnode-kw") => self.jnode_type(),
            Some("xnode-kw") => self.xnode_type(),
            _ => self.name_test(),
        }
    }

    fn name_test(&mut self) -> R {
        let t = match self.peek() {
            Some(_) => self.next(),
            None => return self.fail(),
        };
        Ok(match (t.t, t.v) {
            ("qname", V::Q(p, l)) => form("qname", vec![Sx::Str(p), Sx::Str(l)]),
            ("cl-qualified", V::Q(p, l)) => form("cl-qualified", vec![Sx::Str(p), Sx::Str(l)]),
            ("ncname", V::Str(s)) => Sx::Str(s),
            ("ns-name", V::Str(p)) => form("namespace", vec![Sx::Str(p)]),
            ("wildcard-local", V::Str(l)) => form("wildcard-local", vec![Sx::Str(l)]),
            ("uri-qualified-name", V::U(u, l)) => form("qname-uri", vec![Sx::Str(u), Sx::Str(l)]),
            ("uri-namespace", V::Str(u)) => form("namespace-uri", vec![Sx::Str(u)]),
            ("star", _) => Sx::Star,
            (k, _) if OPERATOR_AS_NCNAME.contains(&k) => Sx::str(k),
            _ => {
                self.i -= 1;
                return self.fail();
            }
        })
    }

    /// KindTest (item() and empty-sequence() are not one).
    fn kind_test(&mut self) -> R {
        let k = self.next().t;
        self.expect("(")?;
        let r = match k {
            "node" | "text" | "comment" | "namespace-node" => form("kind-test", vec![kw(k)]),
            "processing-instruction" => match self.peek() {
                Some("literal") => match self.next().v {
                    V::Str(s) => form("kind-test", vec![kw(k), Sx::Str(collapse_ws(&s))]),
                    _ => unreachable!(),
                },
                Some("ncname") => match self.next().v {
                    V::Str(s) => form("kind-test", vec![kw(k), Sx::Str(s)]),
                    _ => unreachable!(),
                },
                _ => form("kind-test", vec![kw(k)]),
            },
            "document-node" => match self.peek() {
                Some(")") => form("kind-test", vec![kw(k)]),
                Some("element" | "schema-element") => {
                    let inner = self.kind_test()?;
                    form("kind-test", vec![kw(k), inner])
                }
                // DOCUMENT-NODE-NAME-TEST (group 7): under 4.0
                // `document-node(N)' abbreviates `document-node(element(N))'
                // (spec:xpath-40#node-types “Node Types”), N KIND-TEST-NAME's
                _ if self.gen == Generation::Xpath40 => {
                    let name = self.kind_test_name()?;
                    form("kind-test", vec![kw(k), form("kind-test", vec![kw("element"), name])])
                }
                _ => return self.refuse_40("document-node() with a name test"),
            },
            "element" | "attribute" => {
                if self.at(")") {
                    form("kind-test", vec![kw(k)])
                } else {
                    let name = self.kind_test_name()?;
                    let mut v = vec![kw("kind-test"), kw(k), name];
                    if self.eat(",") {
                        v.push(self.type_name()?);
                        if k == "element" && self.eat("?") {
                            v.push(kw("nillable"));
                        }
                    }
                    Sx::List(v)
                }
            }
            "schema-element" | "schema-attribute" => {
                let name = self.element_name()?;
                form("kind-test", vec![kw(k), name])
            }
            _ => unreachable!(),
        };
        self.expect(")")?;
        Ok(r)
    }

    /// KIND-TEST-NAME: one name or `*'; a wildcard or a union is 4.0's.
    fn kind_test_name(&mut self) -> R {
        let name = match self.peek() {
            Some("star") => {
                self.next();
                Sx::Star
            }
            Some("ns-name" | "wildcard-local" | "uri-namespace") => return self.refuse_40("a wildcard or a union of names in a kind test"),
            _ => self.element_name()?,
        };
        if self.at("|") {
            return self.refuse_40("a wildcard or a union of names in a kind test");
        }
        Ok(name)
    }

    /// ElementName / AttribName / TypeName: (:qname P L), (:qname-uri U L),
    /// or an NCName as cl-yacc's default action leaves it, ("L").
    fn element_name(&mut self) -> R {
        match self.peek() {
            Some("qname" | "uri-qualified-name" | "ncname") => {}
            _ => return self.fail(),
        }
        Ok(match self.next().v {
            V::Q(p, l) => form("qname", vec![Sx::Str(p), Sx::Str(l)]),
            V::U(u, l) => form("qname-uri", vec![Sx::Str(u), Sx::Str(l)]),
            V::Str(s) => Sx::List(vec![Sx::Str(s)]),
            _ => unreachable!(),
        })
    }

    fn type_name(&mut self) -> R {
        self.element_name()
    }

    /// FilterExpr / PostfixExpr: a primary and its postfixes, one flat
    /// chain (POSTFIX-CHAIN through POSTFIX-EXPRESSION).
    fn filter_expr(&mut self) -> R {
        let base = self.primary()?;
        let mut ops = Vec::new();
        loop {
            match self.peek() {
                Some("[") => ops.push(self.predicate()?),
                Some("?") => ops.push(self.lookup()?),
                Some("(") => {
                    let args = self.dynamic_call_args(false)?;
                    let mut v = vec![kw("dynamic-call")];
                    v.extend(args);
                    ops.push(Sx::List(v));
                }
                Some("=?>") => return self.refuse_40("the method call =?>"),
                _ => break,
            }
        }
        Ok(if ops.is_empty() { base } else { postfix_chain(base, ops) })
    }

    /// Lookup ::= "?" KeySpecifier: an NCName, an IntegerLiteral, `*' or a
    /// parenthesized expression (a literal, a variable or `.' 4.0's), whose
    /// Expr may be absent — `?()', the IR of `?(())' (cl plan-0222 B4).
    fn lookup(&mut self) -> R {
        self.expect("?")?;
        let key = match self.peek() {
            Some("ncname") => match self.next().v {
                V::Str(s) => Sx::Str(s),
                _ => unreachable!(),
            },
            Some("function-name") => match self.next().v {
                V::Str(s) => Sx::Str(s),
                _ => {
                    self.i -= 1;
                    return Err(ParseError::syntax(self.pos(), "a lookup key is an NCName, not a QName"));
                }
            },
            Some("number") => match self.next().v {
                V::Sx(Sx::Int(n)) => Sx::Int(n),
                // 4.0's other numeric literal keys, parenthesized as the
                // engine writes them (cl plan-0341)
                V::Sx(n) if self.gen == Generation::Xpath40 => form("paren", vec![form("number", vec![n])]),
                _ => {
                    self.i -= 1;
                    return self.refuse_40("a literal, a variable reference or `.' as a lookup key");
                }
            },
            Some("star" | "multiply") => {
                self.next();
                Sx::Star
            }
            Some("(") => {
                self.next();
                if self.eat(")") {
                    form("paren", vec![form("sequence", vec![])])
                } else {
                    let e = self.expr()?;
                    self.expect(")")?;
                    form("paren", vec![e])
                }
            }
            Some("literal" | "variable" | "." | "qname-literal" | "radix-number") if self.gen != Generation::Xpath40 => {
                return self.refuse_40("a literal, a variable reference or `.' as a lookup key")
            }
            // 4.0's KeySpecifier (cl plan-0341): a string literal is the key
            // an NCName would be, a radix integer an integer's, and a
            // variable, `.' or a QName literal the parenthesized expression
            // it is, as the engine writes each
            Some("literal") => match self.next().v {
                V::Str(s) => Sx::Str(s),
                _ => unreachable!(),
            },
            Some("radix-number") => match self.next().v {
                V::Sx(n) => n,
                _ => unreachable!(),
            },
            Some("variable" | "." | "qname-literal") => form("paren", vec![self.primary()?]),
            _ => return self.fail(),
        };
        Ok(form("lookup-op", vec![key]))
    }

    fn primary(&mut self) -> R {
        match self.peek() {
            Some("literal") => match self.next().v {
                V::Str(s) => Ok(form("literal", vec![Sx::Str(s)])),
                _ => unreachable!(),
            },
            Some("number") => match self.next().v {
                V::Sx(n) => Ok(form("number", vec![n])),
                _ => unreachable!(),
            },
            // a hexadecimal or binary integer literal, the lexer's (under
            // 4.0 only): the integer (cl plan-0325)
            Some("radix-number") => match self.next().v {
                V::Sx(n) => Ok(form("number", vec![n])),
                _ => unreachable!(),
            },
            Some("variable") => Ok(form("variable", vec![self.variable()?])),
            // STRING-TEMPLATE (group 8): each variable part's text read as an
            // XPath expression under this generation, a blank one (spaces
            // and comments alone) the empty string; through
            // STRING-PARTS-EXPRESSION, the XQuery reader's shape
            Some("string-template") => {
                let V::Template(parts) = self.next().v else { unreachable!("a template token carries its parts") };
                let mut out = Vec::new();
                for p in parts {
                    out.push(match p {
                        TemplatePart::Fixed(t) => Some(Sx::Str(t)),
                        TemplatePart::Enclosed(t) if blank(&t) => None,
                        TemplatePart::Enclosed(t) => Some(crate::parse_in(&t, self.gen)?),
                    });
                }
                Ok(string_parts_expression(out))
            }
            Some(".") => {
                self.next();
                Ok(form("context-item", vec![]))
            }
            Some("(") => {
                self.next();
                if self.eat(")") {
                    return Ok(form("sequence", vec![]));
                }
                let e = self.expr()?;
                self.expect(")")?;
                Ok(e)
            }
            Some("function-name") => {
                let name = make_function_name(self.next());
                let args = self.dynamic_call_args(true)?;
                let mut v = vec![kw("call"), name];
                v.extend(args);
                Ok(Sx::List(v))
            }
            Some("empty-sequence") if self.peek_at(1) == Some("(") => self.empty_sequence_call(),
            Some(k @ ("text-kw" | "comment-kw")) => self.computed_node_constructor(if k == "text-kw" { "text" } else { "comment" }),
            Some("document-kw" | "element-kw" | "attribute-kw" | "namespace-kw" | "pi-kw") => self.computed_constructor(),
            Some("map-kw") => self.map_constructor(),
            Some("[") => {
                self.next();
                let args = self.arguments("]", false)?;
                self.expect("]")?;
                let mut v = vec![kw("square-array")];
                v.extend(args);
                Ok(Sx::List(v))
            }
            Some("array-kw") => {
                self.next();
                self.expect("{")?;
                let content = if self.at("}") { form("sequence", vec![]) } else { self.expr()? };
                self.expect("}")?;
                Ok(form("curly-array", vec![content]))
            }
            Some("ncname" | "qname" | "uri-qualified-name") if self.peek_at(1) == Some("#") => self.named_function_ref(),
            Some("function-kw") => self.inline_function(),
            Some("?") => {
                let l = self.lookup()?;
                Ok(form("filter", vec![form("context-item", vec![]), l]))
            }
            Some("{") if self.gen == Generation::Xpath40 => self.map_body(),
            Some("{") => self.refuse_40("a map constructor without the map keyword"),
            Some("qname-literal") => self.qname_literal(),
            _ => self.fail(),
        }
    }

    /// EMPTY-SEQUENCE-CALL: the static call of a function named
    /// `empty-sequence', which the kind-test rule makes the empty-sequence
    /// token — a SequenceType reads it in sequence_type, a call here, in
    /// primary position. Refused but under 4.0: XPath 3.1 §A.3 reserves
    /// the name, the 4.0 draft does not (cl plan-0230 B7).
    fn empty_sequence_call(&mut self) -> R {
        let t = self.next();
        let at = t.pos;
        let name = make_function_name(t);
        let args = self.dynamic_call_args(true)?;
        self.require_40(at, "a call of a function named empty-sequence")?;
        let mut v = vec![kw("call"), name];
        v.extend(args);
        Ok(Sx::List(v))
    }

    /// COMPUTED-NODE-CONSTRUCTOR: XPath 4.0's computed text or comment
    /// constructor, "text" / "comment" EnclosedExpr, as (KIND E) — E
    /// (:sequence) for `{}', the IR the XQuery reader builds. Refused but
    /// under 4.0 (cl plan-0230 N1).
    fn computed_node_constructor(&mut self, kind: &'static str) -> R {
        let at = self.next().pos;
        self.expect("{")?;
        let content = if self.at("}") { form("sequence", vec![]) } else { self.expr()? };
        self.expect("}")?;
        self.require_40(at, if kind == "text" { "a computed text constructor" } else { "a computed comment constructor" })?;
        Ok(form(kind, vec![content]))
    }

    /// COMPUTED-CONSTRUCTOR: XPath 4.0's computed document, element,
    /// attribute, namespace or processing-instruction constructor, the
    /// reader's owners' IR — (:document :content (C)), (:element :name N
    /// [:namespace U] :attrs NIL :content (C)), (:attribute :name N
    /// [:namespace U] :value C), (:namespace :prefix|:prefix-expr N :uri C),
    /// (:pi :target N :data C) — C (:sequence) where absent but an
    /// element's (NIL) and a processing instruction's `{''}'. Refused but
    /// under 4.0 (cl plan-0325).
    fn computed_constructor(&mut self) -> R {
        let t = self.next();
        let (at, k) = (t.pos, t.t);
        let name = if k == "document-kw" { None } else { Some(self.computed_node_name()?) };
        self.expect("{")?;
        let content = if self.at("}") { None } else { Some(self.expr()?) };
        self.expect("}")?;
        self.require_40(
            at,
            match k {
                "document-kw" => "a computed document constructor",
                "element-kw" => "a computed element constructor",
                "attribute-kw" => "a computed attribute constructor",
                "namespace-kw" => "a computed namespace constructor",
                _ => "a computed processing-instruction constructor",
            },
        )?;
        let empty = || form("sequence", vec![]);
        let Some((literal, name)) = name else {
            return Ok(form("document", vec![kw("content"), Sx::List(vec![content.unwrap_or_else(empty)])]));
        };
        // COMPUTED-NODE-NAME: #L "L", #P:L "P:L", #Q{U}L "L" in U; a
        // namespace's or a processing instruction's an NCName
        let (node_name, namespace) = match (literal, name) {
            (false, e) => (e, None),
            (true, Sx::Pair(q, l)) => {
                let local = match *l {
                    Sx::Str(s) => s,
                    _ => unreachable!("a QName literal's local name is a string"),
                };
                match (*q, k) {
                    (Sx::Nil, _) => (Sx::Str(local), None),
                    (_, "namespace-kw" | "pi-kw") => return Err(ParseError::syntax(at, "a namespace or processing-instruction constructor's name is an NCName")),
                    (Sx::Str(p), _) => (Sx::Str(format!("{p}:{local}")), None),
                    (q, _) => (Sx::Str(local), Some(q.items()[1].clone())),
                }
            }
            _ => unreachable!("a QName literal carries (QUALIFIER . LOCAL)"),
        };
        let mut v = vec![kw(match k {
            "element-kw" => "element",
            "attribute-kw" => "attribute",
            "namespace-kw" => "namespace",
            _ => "pi",
        })];
        match k {
            "element-kw" | "attribute-kw" => {
                v.extend([kw("name"), node_name]);
                if let Some(u) = namespace {
                    v.extend([kw("namespace"), u]);
                }
                if k == "element-kw" {
                    // an element constructor in the content marked, its
                    // element a copy (cl plan-0649; the engine's
                    // PARSER::COMPUTED-CONSTRUCTOR)
                    v.extend([kw("attrs"), Sx::Nil, kw("content"), content.map_or(Sx::Nil, |c| Sx::List(vec![c.enclosed_content_item()]))]);
                } else {
                    v.extend([kw("value"), content.unwrap_or_else(empty)]);
                }
            }
            "namespace-kw" => v.extend([kw(if literal { "prefix" } else { "prefix-expr" }), node_name, kw("uri"), content.unwrap_or_else(empty)]),
            _ => {
                let data = match content {
                    Some(c) if c != form("literal", vec![Sx::str("")]) => c,
                    _ => empty(),
                };
                v.extend([kw("target"), node_name, kw("data"), data]);
            }
        }
        Ok(Sx::List(v))
    }

    /// CompNodeName / CompNodeNCName: a QName literal, (true, (QUALIFIER .
    /// LOCAL)), or `{E}', (false, E).
    fn computed_node_name(&mut self) -> Result<(bool, Sx), ParseError> {
        if self.at("qname-literal") {
            return match self.next().v {
                V::Sx(q) => Ok((true, q)),
                _ => unreachable!("a QName literal carries its name"),
            };
        }
        self.expect("{")?;
        let e = self.expr()?;
        self.expect("}")?;
        Ok((false, e))
    }

    /// QNAME-LITERAL: `#name', (:qname-literal QUALIFIER LOCAL), `#Q{}L'
    /// `#L'. Refused but under 4.0 (cl plan-0325).
    fn qname_literal(&mut self) -> R {
        let t = self.next();
        let (q, l) = match t.v {
            V::Sx(Sx::Pair(q, l)) => (*q, *l),
            _ => unreachable!("a QName literal carries (QUALIFIER . LOCAL)"),
        };
        self.require_40(t.pos, "a QName literal (#name)")?;
        let q = if q == form("uri", vec![Sx::str("")]) { Sx::Nil } else { q };
        Ok(form("qname-literal", vec![q, l]))
    }

    fn map_constructor(&mut self) -> R {
        self.next();
        self.map_body()
    }

    /// A map constructor's braced entries, after `map' or, in 4.0, without
    /// it (cl plan-0341): (:map-ctor (K . V) …).
    fn map_body(&mut self) -> R {
        self.expect("{")?;
        let mut v = vec![kw("map-ctor")];
        if !self.eat("}") {
            loop {
                let at = self.pos();
                let k = self.expr_single()?;
                if !self.eat(":") {
                    if !matches!(self.peek(), Some("," | "}")) {
                        return self.fail();
                    }
                    v.push(self.keyless_map_entry(at, k)?);
                } else {
                    let val = self.expr_single()?;
                    v.push(Sx::pair(k, val));
                }
                if self.eat("}") {
                    break;
                }
                self.expect(",")?;
            }
        }
        Ok(Sx::List(v))
    }

    /// KEYLESS-MAP-ENTRY: a map constructor entry with no key, `{ E }',
    /// the pair (:entries . E) — its items must be maps, so an atomic
    /// literal (ATOMIC-LITERAL-IR-P) is the type error XPTY0004 as the
    /// text is read. Refused but under 4.0 (cl plan-0325).
    fn keyless_map_entry(&self, at: usize, e: Sx) -> R {
        self.require_40(at, "a map constructor entry with no key")?;
        let number = |x: &Sx| x.is_form("number");
        let atomic = match e.head() {
            Some("literal" | "number" | "qname-literal") => true,
            Some("neg" | "pos") => e.items().get(1).is_some_and(number),
            _ => false,
        };
        if atomic {
            return Err(ParseError::coded("XPTY0004", at, "a map constructor entry with no key must deliver maps, and a literal never does"));
        }
        Ok(Sx::pair(kw("entries"), e))
    }

    /// NamedFunctionRef ::= EQName "#" IntegerLiteral: a decimal or double
    /// arity is XPST0003 (NAMED-FUNCTION-REF-ARITY; cl plan-0222 A).
    fn named_function_ref(&mut self) -> R {
        let t = self.next();
        let name = match t.v {
            V::Str(s) => Sx::Str(s),
            V::Q(p, l) => form("qfunc", vec![Sx::Str(p), Sx::Str(l)]),
            V::U(u, l) => form("qfunc", vec![form("uri", vec![Sx::Str(u)]), Sx::Str(l)]),
            _ => unreachable!(),
        };
        self.expect("#")?;
        match self.peek() {
            Some("number") => match self.next().v {
                V::Sx(n @ Sx::Int(_)) => Ok(form("named-fn-ref", vec![name, n])),
                V::Sx(_) => {
                    self.i -= 1;
                    Err(ParseError::syntax(self.pos(), "a named function reference's arity is an IntegerLiteral"))
                }
                _ => unreachable!(),
            },
            _ => self.fail(),
        }
    }

    /// InlineFunctionExpr: (:inline-fn PARAMS RETURN-TYPE BODY).
    fn inline_function(&mut self) -> R {
        let at = self.next().pos;
        if self.at("{") {
            return self.focus_function(at);
        }
        self.expect("(")?;
        let mut params = Vec::new();
        if !self.at(")") {
            loop {
                let name = self.variable()?;
                let ty = if self.eat("as") { self.sequence_type()? } else { Sx::Nil };
                params.push(form("fn-param", vec![name, ty]));
                if !self.eat(",") {
                    break;
                }
            }
        }
        self.expect(")")?;
        let rt = if self.eat("as") { self.sequence_type()? } else { Sx::Nil };
        self.expect("{")?;
        let body = if self.at("}") { form("sequence", vec![]) } else { self.expr()? };
        self.expect("}")?;
        Ok(form("inline-fn", vec![Sx::list(params), rt, body]))
    }

    /// FOCUS-FUNCTION: `fn { E }' / `function { E }', the inline function
    /// it is defined as, `function($Z as item()*) as item()* { $Z -> (E) }':
    /// (:inline-fn ((:fn-param Z NIL)) NIL (:pipeline (:variable Z) E)), Z
    /// +IMPLICIT-VARIABLE+, E (:sequence) for `{}'. Refused but under 4.0
    /// (cl plan-0325).
    fn focus_function(&mut self, at: usize) -> R {
        self.expect("{")?;
        let body = if self.at("}") { form("sequence", vec![]) } else { self.expr()? };
        self.expect("}")?;
        self.require_40(at, "a focus function")?;
        let z = || Sx::str(IMPLICIT_VARIABLE);
        Ok(form("inline-fn", vec![Sx::List(vec![form("fn-param", vec![z(), Sx::Nil])]), Sx::Nil, form("pipeline", vec![form("variable", vec![z()]), body])]))
    }

    /// SequenceType: empty-sequence(), or an ItemType and its occurrence
    /// indicator, which is always read when one follows (the shift the
    /// grammar's muffled conflict takes; XPath 3.1 A.1.2,
    /// xgc:occurrence-indicators).
    fn sequence_type(&mut self) -> R {
        if self.at("empty-sequence") {
            self.next();
            self.expect("(")?;
            self.expect(")")?;
            return Ok(form("seq-type", vec![form("kind-test", vec![kw("empty-sequence")])]));
        }
        let t = self.item_type()?;
        let occ = match self.peek() {
            Some("?") => "?",
            Some("star" | "multiply") => "*",
            Some("+") => "+",
            _ => return Ok(form("seq-type", vec![t])),
        };
        self.next();
        Ok(form("seq-type", vec![t, kw(occ)]))
    }

    fn item_type(&mut self) -> R {
        self.enter()?;
        let r = self.item_type_here();
        self.depth -= 1;
        r
    }

    fn item_type_here(&mut self) -> R {
        match self.peek() {
            Some("qname" | "uri-qualified-name" | "ncname") => self.atomic_type(),
            Some(t) if KIND_TESTS.contains(&t) => self.kind_test(),
            Some("item") => {
                self.next();
                self.expect("(")?;
                self.expect(")")?;
                Ok(form("kind-test", vec![kw("item")]))
            }
            Some("function-kw") => {
                self.next();
                self.expect("(")?;
                if self.eat("star") {
                    self.expect(")")?;
                    return Ok(form("function-test", vec![kw("wildcard")]));
                }
                let mut types = Vec::new();
                if !self.at(")") {
                    loop {
                        if self.at("variable") {
                            return self.refuse_40("a parameter name in a function type");
                        }
                        types.push(self.sequence_type()?);
                        if !self.eat(",") {
                            break;
                        }
                    }
                }
                self.expect(")")?;
                self.expect("as")?;
                let rt = self.sequence_type()?;
                Ok(form("function-test", vec![Sx::list(types), rt]))
            }
            Some("map-kw") => {
                self.next();
                self.expect("(")?;
                if self.eat("star") {
                    self.expect(")")?;
                    return Ok(form("map-test", vec![]));
                }
                if !matches!(self.peek(), Some("qname" | "uri-qualified-name" | "ncname")) {
                    return self.typed_map_type();
                }
                let k = self.atomic_type()?;
                self.expect(",")?;
                let v = self.sequence_type()?;
                self.expect(")")?;
                Ok(form("map-test", vec![k, v]))
            }
            Some("array-kw") => {
                self.next();
                self.expect("(")?;
                if self.eat("star") {
                    self.expect(")")?;
                    return Ok(form("array-test", vec![]));
                }
                let t = self.sequence_type()?;
                self.expect(")")?;
                Ok(form("array-test", vec![t]))
            }
            Some("(") => {
                self.next();
                let t = self.item_type()?;
                if self.at("|") {
                    if self.gen != Generation::Xpath40 {
                        return self.refuse_40("a choice item type");
                    }
                    // (:choice-type T1 T2 …), the alternatives as written
                    // and nested (PARSE:CHOICE-ITEM-TYPE, cl plan-0341)
                    let mut v = vec![kw("choice-type"), t];
                    while self.eat("|") {
                        v.push(self.item_type()?);
                    }
                    self.expect(")")?;
                    return Ok(Sx::List(v));
                }
                self.expect(")")?;
                Ok(t)
            }
            Some("enum-kw") => self.enumeration_type(),
            Some("record-kw") => self.record_type(),
            Some("jnode-kw") => self.jnode_type(),
            Some("xnode-kw") => self.xnode_type(),
            _ => self.fail(),
        }
    }

    /// TYPED-MAP-TYPE with a key written as an ItemType, `map(KEY, V)' after
    /// `map(': (:map-test KEY V), refused but under 4.0, and XPST0152 unless
    /// KEY is a generalized atomic type's form — a type name (parenthesized)
    /// or an enumeration (GENERALIZED-ATOMIC-TYPE-FORM-P; this parser reads
    /// no choice type) — cl plan-0325.
    fn typed_map_type(&mut self) -> R {
        let at = self.pos();
        let k = self.item_type()?;
        self.expect(",")?;
        let v = self.sequence_type()?;
        self.expect(")")?;
        self.require_40(at, "a map type whose key type is not a type name")?;
        if !matches!(k.head(), Some("atomic-type" | "enum-type")) {
            return Err(ParseError::coded("XPST0152", at, "the key type of a map type must be a generalized atomic type"));
        }
        Ok(form("map-test", vec![k, v]))
    }

    /// ENUMERATION-TYPE: "enum" "(" (StringLiteral ++ ",") ")", (:enum-type
    /// VALUE…) in the order written. Refused but under 4.0.
    fn enumeration_type(&mut self) -> R {
        let at = self.next().pos;
        self.expect("(")?;
        let mut v = vec![kw("enum-type")];
        loop {
            match self.expect("literal")?.v {
                V::Str(s) => v.push(Sx::Str(s)),
                _ => unreachable!("a literal token carries its value"),
            }
            if !self.eat(",") {
                break;
            }
        }
        self.expect(")")?;
        self.require_40(at, "an enumeration type")?;
        Ok(Sx::List(v))
    }

    /// RECORD-TYPE: `record(*)' (:record-type :wildcard), else (:record-type
    /// (NAME SEQUENCE-TYPE)…), FieldDeclaration ::= (NCName | StringLiteral)
    /// ("as" SequenceType)?, item()* where no type is declared, XPST0021 for
    /// a name declared twice. Refused but under 4.0.
    fn record_type(&mut self) -> R {
        let at = self.next().pos;
        self.expect("(")?;
        if self.eat("star") {
            self.expect(")")?;
            self.require_40(at, "a record type")?;
            return Ok(form("record-type", vec![kw("wildcard")]));
        }
        let mut fields: Vec<(String, Sx)> = Vec::new();
        if !self.at(")") {
            loop {
                let name = match self.peek() {
                    Some("ncname" | "literal") => match self.next().v {
                        V::Str(s) => s,
                        _ => unreachable!("an NCName or a literal carries its text"),
                    },
                    _ => return self.fail(),
                };
                let ty = if self.eat("as") { self.sequence_type()? } else { form("seq-type", vec![form("kind-test", vec![kw("item")]), kw("*")]) };
                fields.push((name, ty));
                if !self.eat(",") {
                    break;
                }
            }
        }
        self.expect(")")?;
        self.require_40(at, "a record type")?;
        let mut v = vec![kw("record-type")];
        for (i, (name, ty)) in fields.iter().enumerate() {
            if fields[..i].iter().any(|(n, _)| n == name) {
                return Err(ParseError::coded("XPST0021", at, format!("the field name {name:?} is declared twice in a record type")));
            }
            v.push(Sx::List(vec![Sx::Str(name.clone()), ty.clone()]));
        }
        Ok(Sx::List(v))
    }

    /// JNODE-TYPE: "jnode" "(" (KEY ("," SequenceType)?)? ")", (:jnode-type
    /// KEY TYPE) — KEY `*' (also where none is written), :root for `()', or
    /// (:key VALUE) by JNODE-TYPE-KEY; TYPE NIL where none is written.
    /// Refused but under 4.0.
    fn jnode_type(&mut self) -> R {
        let at = self.next().pos;
        self.expect("(")?;
        let (key, ty) = if self.at(")") {
            (kw("*"), Sx::Nil)
        } else {
            let key = self.jnode_type_key()?;
            let ty = if self.eat(",") { self.sequence_type()? } else { Sx::Nil };
            (key, ty)
        };
        self.expect(")")?;
        self.require_40(at, "a JNode type")?;
        Ok(form("jnode-type", vec![key, ty]))
    }

    /// JNODE-TYPE-KEY: `*', `()' (:root), or a constant folded to (:key
    /// VALUE) — an NCName or a string its string, a numeric literal its
    /// value (negated after `-'), `true()' / `false()' :true / :false; a
    /// QName literal or another call is refused.
    fn jnode_type_key(&mut self) -> R {
        let value = match self.peek() {
            Some("star") => {
                self.next();
                return Ok(kw("*"));
            }
            Some("(") => {
                self.next();
                self.expect(")")?;
                return Ok(kw("root"));
            }
            Some("ncname" | "literal") => match self.next().v {
                V::Str(s) => Sx::Str(s),
                _ => unreachable!("an NCName or a literal carries its text"),
            },
            Some("number") => match self.next().v {
                V::Sx(n) => n,
                _ => unreachable!("a number token carries its value"),
            },
            // a radix literal, the lexer's under 4.0 (cl plan-0325)
            Some("radix-number") => match self.next().v {
                V::Sx(n) => n,
                _ => unreachable!("a number token carries its value"),
            },
            Some("-") if matches!(self.peek_at(1), Some("number" | "radix-number")) => {
                self.next();
                match self.next().v {
                    V::Sx(n) => negate_numeric_constant(n),
                    _ => unreachable!("a number token carries its value"),
                }
            }
            Some("function-name") if self.peek_at(1) == Some("(") && self.peek_at(2) == Some(")") => {
                let k = match &self.toks[self.i].v {
                    V::Str(s) if s == "true" => "true",
                    V::Str(s) if s == "false" => "false",
                    _ => return Err(ParseError::syntax(self.pos(), "the key of a JNode type is *, (), a name or a constant")),
                };
                self.i += 3;
                kw(k)
            }
            _ => return self.fail(),
        };
        Ok(form("key", vec![value]))
    }

    /// XNODE-TYPE: `xnode()', (:kind-test :xnode). Refused but under 4.0.
    fn xnode_type(&mut self) -> R {
        let at = self.next().pos;
        self.expect("(")?;
        self.expect(")")?;
        self.require_40(at, "the type xnode()")?;
        Ok(form("kind-test", vec![kw("xnode")]))
    }

    fn atomic_type(&mut self) -> R {
        Ok(match self.next().v {
            V::Q(p, l) => form("atomic-type", vec![Sx::Str(p), Sx::Str(l)]),
            V::U(u, l) => form("atomic-type", vec![form("uri", vec![Sx::Str(u)]), Sx::Str(l)]),
            V::Str(s) => form("atomic-type", vec![Sx::Nil, Sx::Str(s)]),
            _ => unreachable!(),
        })
    }

    /// SingleType ::= SimpleTypeName "?"? (a CastTarget beyond a name is
    /// 4.0's: of it, the enumeration and record types are read, as
    /// CAST-TARGET takes them).
    fn single_type(&mut self) -> R {
        match self.peek() {
            Some("qname" | "uri-qualified-name" | "ncname") => {}
            Some("enum-kw" | "record-kw") => {
                let t = self.item_type()?;
                return Ok(if self.eat("?") { form("single-type", vec![t, kw("optional")]) } else { form("single-type", vec![t]) });
            }
            // CAST-TARGET: a choice of generalized atomic types — or one
            // parenthesized — under 4.0 (spec:xpath-40#id-cast “Cast”: `The
            // target type may be any of the following: A generalized atomic
            // type …'), XPST0080 for any other item type (group 3)
            Some("(") if self.gen == Generation::Xpath40 => {
                let at = self.pos();
                let t = self.item_type()?;
                if !generalized_atomic(&t) {
                    return Err(ParseError::coded("XPST0080", at, format!("{} is not a permitted target type for cast or castable", t.head().unwrap_or("?"))));
                }
                return Ok(if self.eat("?") { form("single-type", vec![t, kw("optional")]) } else { form("single-type", vec![t]) });
            }
            Some("(" | "map-kw" | "array-kw") => return self.refuse_40("a cast target that is not a type name"),
            _ => return self.fail(),
        }
        let t = self.atomic_type()?;
        Ok(if self.eat("?") { form("single-type", vec![t, kw("optional")]) } else { form("single-type", vec![t]) })
    }
}

/// A binary operator token's level (operators.lisp's binding power, but
/// that XPath 4.0's otherwise level, 4, stands between the comparisons and
/// `||', each level after it one above its binding power) and
/// IR head.
fn binary_operator(t: &str) -> Option<(u8, &'static str)> {
    Some(match t {
        "or" => (1, "or"),
        "and" => (2, "and"),
        "=" => (3, "="),
        "!=" => (3, "/="),
        "<" => (3, "<"),
        "<=" => (3, "<="),
        ">" => (3, ">"),
        ">=" => (3, ">="),
        "eq" => (3, "eq"),
        "ne" => (3, "ne"),
        "lt" => (3, "lt"),
        "le" => (3, "le"),
        "gt" => (3, "gt"),
        "ge" => (3, "ge"),
        "is" => (3, "is"),
        "<<" => (3, "precedes"),
        ">>" => (3, "follows"),
        // XPath 4.0's (+OPERATOR-KEYWORDS-40+; `precedes' and `follows'
        // arrive as `<<' and `>>')
        "is-not" => (3, "is-not"),
        "precedes-or-is" => (3, "precedes-or-is"),
        "follows-or-is" => (3, "follows-or-is"),
        // XPath 4.0: ComparisonExpr ::= OtherwiseExpr (… OtherwiseExpr)?,
        // OtherwiseExpr ::= StringConcatExpr ("otherwise"
        // StringConcatExpr)* — the lexer makes the token under 4.0 only
        // (cl plan-0366)
        "otherwise" => (4, "otherwise"),
        "||" => (5, "string-concat"),
        "to" => (6, "to"),
        "+" => (7, "+"),
        "-" => (7, "-"),
        "multiply" => (8, "*"),
        "div" => (8, "div"),
        "idiv" => (8, "idiv"),
        "mod" => (8, "mod"),
        "union" | "|" => (9, "union"),
        "intersect" => (10, "intersect"),
        "except" => (10, "except"),
        // XPath 4.0: IntersectExceptExpr's operands are ButWithExprs,
        // ButWithExpr ::= InstanceofExpr ("but" "with" InstanceofExpr)*,
        // (:but-with RECORD CHANGES) (PARSER:BUT-WITH-EXPRESSION; the lexer
        // makes the token under 4.0 only)
        "but-with" => (11, "but-with"),
        _ => return None,
    })
}

/// TEXT is nothing but whitespace and comments (STRING-TEMPLATE's
/// BLANK-P).
fn blank(text: &str) -> bool {
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    loop {
        while i < chars.len() && crate::lex::xml_space(chars[i]) {
            i += 1;
        }
        if i + 1 < chars.len() && chars[i] == '(' && chars[i + 1] == ':' {
            let mut depth = 1;
            i += 2;
            while depth > 0 && i < chars.len() {
                if i + 1 < chars.len() && chars[i] == '(' && chars[i + 1] == ':' {
                    depth += 1;
                    i += 2;
                } else if i + 1 < chars.len() && chars[i] == ':' && chars[i + 1] == ')' {
                    depth -= 1;
                    i += 2;
                } else {
                    i += 1;
                }
            }
            if depth > 0 {
                return false;
            }
        } else {
            return i >= chars.len();
        }
    }
}

/// BINDING-FORM: (:binding V E), or (:binding V E :type T) when the
/// binding declares a type.
fn binding_form(v: Sx, e: Sx, t: Option<Sx>) -> Sx {
    match t {
        Some(t) => form("binding", vec![v, e, kw("type"), t]),
        None => form("binding", vec![v, e]),
    }
}

/// GENERALIZED-ATOMIC-TYPE-FORM-P: a type name, an enumeration, or a choice
/// whose every alternative is one.
fn generalized_atomic(t: &Sx) -> bool {
    match t.head() {
        Some("atomic-type" | "enum-type") => true,
        Some("choice-type") => t.items()[1..].iter().all(generalized_atomic),
        _ => false,
    }
}

/// %NEGATE-NUMERIC-CONSTANT: a numeric literal's value with its sign
/// changed (`-' before a JNode type's constant); a zero keeps its spelling.
fn negate_numeric_constant(n: Sx) -> Sx {
    let neg = |s: String| if s.chars().all(|c| matches!(c, '0' | '.')) { s } else { format!("-{s}") };
    match n {
        Sx::Int(s) => Sx::Int(neg(s)),
        Sx::Dec(s, scale) => Sx::Dec(neg(s), scale),
        Sx::Dbl(x) => Sx::Dbl(-x),
        Sx::Kw("+inf") => Sx::Kw("-inf"),
        other => other,
    }
}

/// MAKE-FUNCTION-NAME: an NCName a string, a QName (:qfunc P L), a
/// URIQualifiedName (:qfunc (:uri U) L).
fn make_function_name(t: Tok) -> Sx {
    match t.v {
        V::Str(s) => Sx::Str(s),
        V::Q(p, l) => form("qfunc", vec![Sx::Str(p), Sx::Str(l)]),
        V::U(u, l) => form("qfunc", vec![form("uri", vec![Sx::Str(u)]), Sx::Str(l)]),
        _ => unreachable!(),
    }
}

/// AXIS-KEYWORD: XPath 3.1's thirteen axes, and under 4.0 the item axis
/// (AXIS-NAME-40-P), whose step is the plain (:item TEST PREDICATE…) (cl
/// plan-0321), and the four -or-self axes, whose step AXIS-STEP-FORM
/// writes (cl plan-0325).
fn axis_keyword(name: &str, gen: Generation) -> Option<&'static str> {
    if crate::lex::axis_name_40(name, gen) {
        return Some(crate::lex::or_self_axis(name).map_or("item", |(a, ..)| *a));
    }
    ["child", "descendant", "attribute", "self", "descendant-or-self", "following-sibling", "following", "namespace", "parent", "ancestor", "preceding-sibling", "preceding", "ancestor-or-self"]
        .into_iter()
        .find(|a| *a == name)
}

/// ABBREV-FORWARD-STEP-DEFAULT-AXIS, an expression's (document-node()
/// takes `child').
fn default_axis(test: &Sx) -> &'static str {
    if test.is_form("kind-test") {
        match test.items().get(1) {
            Some(Sx::Kw("attribute" | "schema-attribute")) => return "attribute",
            Some(Sx::Kw("namespace-node")) => return "namespace",
            _ => {}
        }
    }
    "child"
}
