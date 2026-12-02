//! cl plan-0517 (decision 849): every expression of a module simple or
//! updating, and the static errors of the XQuery Update Facility 3.0's
//! category rules (XQUF 3.0 §2.2, XQUF 3.0 §4, XQUF 3.0 §7) — the CL
//! engine's walker (src/xquery-update/static.lisp XQUF-CATEGORY) as Swift's
//! UpdateCategories ports it (cl plan-0491), over the IR the reader writes.
//!
//! XQUF 3.0 §2.2: `An updating expression is an expression that can return
//! a non-empty pending update list. This includes basic updating
//! expressions, static function calls to an updating function, or any
//! expression that directly contains an updating expression.' 3.0 is
//! permissive where 1.0 was not: most operands may be of either category,
//! and XUST0001 is raised only where a rule prohibits an updating one — a
//! FLWOR clause other than return (XQUF 3.0 §7.1), the test of a
//! conditional, typeswitch or switch and a switch's case operands (XQUF 3.0
//! §7.2 to XQUF 3.0 §7.4), every expression XQUF 3.0 §7.13 calls other, a
//! variable's or a context item's value (XQUF 3.0 §4.3, XQUF 3.0 §4.4), a
//! simple function's body (XQUF 3.0 §4.2).
//!
//! THE WALKER (cl plan-0573, decision 959: every form the reader writes).
//! The basic updating expressions are insert, delete, replace node, replace
//! value of node, rename and invoke updating; copy modify and transform
//! with are a FLWOR over `xquf-copy' and `xquf-modify' (cl plan-0534). A
//! static call of a function the module declares %updating (or with the
//! bare keyword, which the reader writes as %updating), or of fn:put#2 or
//! #3 (`fn:put is an updating function', XQUF 3.0 §6.1), is updating
//! unless it is a partial application (XQUF 3.0 §7.10) — the call matched
//! by its expanded name and arity, the module's namespaces resolving a
//! prefix (CL's FUNCTION-REGISTRY-KEY). XUST0033 for two %updating or
//! %simple annotations on one declaration or inline function, XUST0032 for
//! either on a variable declaration (XQUF 3.0 §2.3.1). An inline function
//! is a simple expression whatever its body (XQUF 3.0 §7.9); with an
//! updating body and no %updating it returns an updating function, which
//! the evaluator marks itself (CL's walker writes the mark into the IR at
//! evaluation, after the export wrote it). A library module's own
//! declarations are not seen here: a call of an updating function it
//! declares is a call of a simple one to this walker (CL walks each
//! imported library; no export row reads one's updating function from the
//! module that imports it).
//!
//! WHEN. CL's walker runs as the query is evaluated (XQUF-QUERY-EXTENT), so
//! the export's IR of a text it refuses is the plain IR: the walker's
//! answer is a module member of its own ([`category`]), beside the members
//! the parity run compares, and the runner judges it where CL raises it.

use super::actions::{ReadError, XQX_PREDECLARED};
use super::sx::Sx;
use super::write::{FN_URI, XQUERY_PREDECLARED};

/// XQUF 3.0 §2.2's basic updating expressions: `Basic updating expression
/// are always classified as updating expressions.'
const BASIC: &[&str] = &["xquf-insert", "xquf-delete", "xquf-replace-node", "xquf-replace-value", "xquf-rename", "xquf-invoke-updating"];

/// Heads whose category is the OR of their operands', none prohibited: the
/// comma (XQUF 3.0 §7.6), try/catch (XQUF 3.0 §7.5), an extension
/// expression (XQUF 3.0 §7.8), the node constructors (XQUF 3.0 §7.12), and
/// the module's stamps around its body, which are no expressions of the
/// query's (CL's +XQUF-TRANSPARENT-HEADS+ and +MODULE-STAMP-HEADS+).
const TRANSPARENT: &[&str] = &[
    "sequence", "try", "extension", "element", "attribute", "text", "comment", "pi", "document", "namespace", "language-version", "prolog-namespaces", "import-schemas", "construction-mode", "serialization-parameters", "with-user-functions", "revalidation", "static-base-uri", "default-collation", "default-order-empty", "element-namespace-fixed", "default-element-namespace", "decimal-formats", "copy-namespaces", "ordered", "unordered",
];

const XQUERY_NS: &str = "http://www.w3.org/2012/xquery";

/// Is the module or expression IR updating? XUST0001, XUST0032 or XUST0033
/// (a [`ReadError`] of that code) where a rule prohibits.
pub fn category(ir: &Sx) -> Result<bool, ReadError> {
    category_in(ir, &[])
}

/// [`category`], NAMESPACES the prolog's bindings (the reader's second
/// answer), in which the module's function names are expanded beside the
/// predeclared prefixes.
pub fn category_in(ir: &Sx, namespaces: &[(String, String)]) -> Result<bool, ReadError> {
    let mut ns: Vec<(String, String)> = namespaces.to_vec();
    if let (Some(Sx::Str(p)), Some(Sx::Str(u))) = (ir.getf(1, "prefix"), ir.getf(1, "uri")) {
        ns.push((p.clone(), u.clone()));
    }
    ns.extend(XQX_PREDECLARED.iter().chain(XQUERY_PREDECLARED).map(|(p, u)| (p.to_string(), u.to_string())));
    let mut fns: Vec<(String, String, usize)> = vec![(FN_URI.into(), "put".into(), 2), (FN_URI.into(), "put".into(), 3)];
    fns.extend(declared_updating(ir, &ns));
    Walker { fns, ns }.walk(ir)
}

fn xust0001(place: &str) -> ReadError {
    ReadError { code: "XUST0001".into(), message: format!("an updating expression is used {place}, which XQUF 3.0's category rules prohibit") }
}

/// A function NAME's expanded (URI, local) — a declaration's (`"l"', `("p"
/// "l")', `((:uri U) "l")') or a call's (`"l"', `(:qfunc "p" "l")',
/// `(:qfunc (:uri U) "l")') — in NS; None for a prefix NS does not bind.
fn expanded(name: &Sx, ns: &[(String, String)]) -> Option<(String, String)> {
    let parts = match name {
        Sx::Str(l) => return Some((FN_URI.into(), l.clone())),
        Sx::List(v) if v.len() == 3 && v[0] == Sx::Kw("qfunc") => &v[1..],
        Sx::List(v) if v.len() == 2 => &v[..],
        _ => return None,
    };
    let Sx::Str(local) = &parts[1] else { return None };
    let uri = match &parts[0] {
        Sx::Str(p) => ns.iter().find(|(q, _)| q == p)?.1.clone(),
        u if u.head() == Some("uri") => match u.items().get(1) {
            Some(Sx::Str(s)) => s.clone(),
            _ => return None,
        },
        _ => return None,
    };
    Some((uri, local.clone()))
}

/// The annotation list ANNOTATIONS (each `((URI . LOCAL) VALUE …)') holds
/// %LOCAL in the XQuery namespace.
fn annotated(annotations: Option<&Sx>, local: &str) -> bool {
    annotations.map(Sx::items).unwrap_or(&[]).iter().any(|a| matches!(a.items().first(), Some(Sx::Pair(u, l)) if **u == Sx::str(XQUERY_NS) && **l == Sx::str(local)))
}

/// XUST0033 when ANNOTATIONS holds more than one %updating or %simple
/// (XQUF 3.0 §2.3.1, XQUF 3.0 §7.9; CL's XQUF-REFUSE-CATEGORY-ANNOTATIONS).
fn refuse_category_annotations(annotations: Option<&Sx>, what: &str) -> Result<(), ReadError> {
    let n = annotations
        .map(Sx::items)
        .unwrap_or(&[])
        .iter()
        .filter(|a| matches!(a.items().first(), Some(Sx::Pair(u, l)) if **u == Sx::str(XQUERY_NS) && (**l == Sx::str("updating") || **l == Sx::str("simple"))))
        .count();
    if n > 1 {
        return Err(ReadError { code: "XUST0033".into(), message: format!("{what} carries more than one %updating or %simple annotation") });
    }
    Ok(())
}

/// The arities a declaration's PARAMS admit: from its required parameters
/// to all of them (a 4.0 parameter with a default is optional; CL's
/// FUNCTION-ARITY-RANGE).
fn arities(params: Option<&Sx>) -> std::ops::RangeInclusive<usize> {
    let ps = params.map(Sx::items).unwrap_or(&[]);
    let required = ps.iter().filter(|p| p.getf(1, "default").is_none()).count();
    required..=ps.len()
}

/// The module's own %updating functions, (URI, LOCAL, ARITY), each at every
/// arity of its range (CL's DECLARED-UPDATING-FUNCTIONS).
fn declared_updating(ir: &Sx, ns: &[(String, String)]) -> Vec<(String, String, usize)> {
    let mut module = ir;
    while matches!(module.head(), Some("language-version" | "prolog-namespaces" | "import-schemas" | "construction-mode" | "serialization-parameters")) {
        module = module.items().get(2).unwrap_or(&Sx::Nil);
    }
    let mut out = Vec::new();
    for decl in module.getf(1, "prolog").map(Sx::items).unwrap_or(&[]) {
        if decl.head() == Some("function") && annotated(key_value(decl, "annotations"), "updating") {
            if let Some((uri, local)) = decl.items().get(1).and_then(|n| expanded(n, ns)) {
                for a in arities(key_value(decl, "params")) {
                    out.push((uri.clone(), local.clone(), a));
                }
            }
        }
    }
    out
}

/// The value after KEY among a declaration's items (CL's IR-KEY-VALUE: a
/// tail that is no property list throughout).
fn key_value<'a>(form: &'a Sx, key: &str) -> Option<&'a Sx> {
    let items = form.items();
    items.iter().position(|x| *x == Sx::Kw(super::sx::leak(key))).and_then(|i| items.get(i + 1))
}

/// Is a static call's argument list a partial application (an argument, or
/// a keyword argument's value, a placeholder)?
fn partial(arguments: &[Sx]) -> bool {
    arguments.iter().any(|a| a.head() == Some("placeholder") || (a.head() == Some("keyword-argument") && a.items().get(2).and_then(Sx::head) == Some("placeholder")))
}

struct Walker {
    /// the functions known updating: fn:put#2, #3 and the module's own
    fns: Vec<(String, String, usize)>,
    ns: Vec<(String, String)>,
}

impl Walker {
    /// Is any of FORMS updating? Every one is walked, so each applies its
    /// own rules, before the answer (CL's XQUF-SOME-UPDATING-P).
    fn any(&self, forms: &[Sx]) -> Result<bool, ReadError> {
        let mut updating = false;
        for f in forms {
            if self.walk(f)? {
                updating = true;
            }
        }
        Ok(updating)
    }

    fn simple_only(&self, forms: &[Sx], place: &str) -> Result<(), ReadError> {
        if self.any(forms)? {
            return Err(xust0001(place));
        }
        Ok(())
    }

    /// The category of F, true for updating.
    fn walk(&self, f: &Sx) -> Result<bool, ReadError> {
        match f {
            Sx::Pair(a, b) => Ok(self.walk(a)? | self.walk(b)?),
            Sx::List(items) => match items.first() {
                Some(Sx::Kw(head)) => self.rule(head, f, &items[1..]),
                _ => self.any(items),
            },
            _ => Ok(false),
        }
    }

    fn rule(&self, head: &str, f: &Sx, rest: &[Sx]) -> Result<bool, ReadError> {
        let nth = |i: usize| rest.get(i).unwrap_or(&Sx::Nil);
        if BASIC.contains(&head) {
            // `The SourceExpr and TargetExpr can be expressions of any
            // category' (XQUF 3.0 §5.1, and so for XQUF 3.0 §5.2 to XQUF 3.0
            // §5.5)
            self.any(rest)?;
            return Ok(true);
        }
        if TRANSPARENT.contains(&head) {
            return self.any(rest);
        }
        match head {
            "main-module" | "library-module" | "module" => {
                for decl in f.getf(1, "prolog").map(Sx::items).unwrap_or(&[]) {
                    self.declaration(decl)?;
                }
                self.walk(f.getf(1, "body").unwrap_or(&Sx::Nil))
            }
            "flwor" => {
                // XQUF 3.0 §7.1: `If any ForClause, LetClause, WindowClause,
                // WhereClause, GroupByClause, or OrderByClause has operand
                // expressions that are an updating expression, an error is
                // raised [err:XUST0001]'; the FLWOR's category is its
                // return's — and a copy modify's copy clause, a let over
                // (:xquf-copy S) here, may be of either category and makes it
                // updating (cl plan-0534, CL's XQUF-COPY-CATEGORY: XQUF 3.0
                // §5.6)
                let mut updating = false;
                let mut copy_updating = false;
                for clause in rest {
                    let operands = clause.items().get(1..).unwrap_or(&[]);
                    if clause.head() == Some("return") {
                        updating = self.any(operands)?;
                    } else if is_copy_clause(clause) {
                        copy_updating |= self.walk(&clause.items()[3])?;
                    } else {
                        self.simple_only(operands, "in a FLWOR clause other than return")?;
                    }
                }
                Ok(updating || copy_updating)
            }
            // a copy clause's source (cl plan-0534): `If any of the copy
            // modify expression's copy or return clauses have operand
            // expressions that are updating expressions, then the copy
            // modify expression is a updating expression' (XQUF 3.0 §5.6)
            "xquf-copy" => self.walk(nth(0)),
            // (:xquf-modify VARS MODIFY RETURN): the modify clause of either
            // category (XQUF 3.0 §5.6), the return's category the
            // expression's
            "xquf-modify" => {
                self.walk(nth(1))?;
                self.walk(nth(2))
            }
            // transform with's `$v!(U)' (XQUF 3.0 §5.7): U's category
            "xquf-focus" => self.walk(nth(1)),
            "let" | "for" => {
                // the FLWOR the reader writes as XPath's, (HEAD BINDINGS BODY)
                self.simple_only(&rest[..rest.len().min(1)], "in a for or let clause")?;
                self.walk(nth(1))
            }
            "if" => {
                // XQUF 3.0 §7.4: `If test is an updating expression, an
                // error is raised [err:XUST0001].'
                self.simple_only(&rest[..rest.len().min(1)], "as a conditional's test")?;
                self.any(rest.get(1..).unwrap_or(&[]))
            }
            "typeswitch" | "switch" => {
                // XQUF 3.0 §7.2 and XQUF 3.0 §7.3: the test, and a switch's
                // case operands, simple; each clause's last element is its
                // branch
                self.simple_only(&rest[..rest.len().min(1)], "as a typeswitch or switch test")?;
                let mut branches = Vec::new();
                for c in rest.get(1..).unwrap_or(&[]) {
                    let parts = c.items().get(1..).unwrap_or(&[]);
                    if let Some((last, operands)) = parts.split_last() {
                        self.simple_only(operands, "as a case operand")?;
                        branches.push(last.clone());
                    }
                }
                self.any(&branches)
            }
            "call" => {
                // XQUF 3.0 §7.10: `A function call of an updating function is
                // an updating expression. The argument expressions … can be
                // expressions of any category' — and a partial application
                // of one `is a simple expression returning an updating
                // function'
                let arguments = rest.get(1..).unwrap_or(&[]);
                let any = self.any(arguments)?;
                let updating = !partial(arguments) && expanded(nth(0), &self.ns).is_some_and(|(u, l)| self.fns.iter().any(|(fu, fl, a)| *fu == u && *fl == l && *a == arguments.len()));
                Ok(updating || any)
            }
            "filter" => {
                // a dynamic function invocation (XQUF 3.0 §7.11): its
                // PrimaryExpr and arguments of any category; any other filter
                // is an other expression
                if rest.iter().skip(1).all(|x| x.head() == Some("dynamic-call")) {
                    return self.any(rest);
                }
                self.simple_only(rest, "as an operand of filter")?;
                Ok(false)
            }
            "dynamic-call" => self.any(rest),
            // (HEAD NAME-OR-TESTS EXPR): its expression's category
            "keyword-argument" | "catch" => self.walk(nth(1)),
            "inline-fn" => {
                // XQUF 3.0 §7.9: a simple expression; `If %simple is
                // specified: The FunctionBody must not be an updating
                // expression [err:XUST0001]'; with an updating body and no
                // %updating it returns an updating function
                let annotations = key_value(f, "annotations");
                refuse_category_annotations(annotations, "an inline function")?;
                if self.walk(nth(2))? && annotated(annotations, "simple") {
                    return Err(xust0001("as the body of a %simple inline function"));
                }
                Ok(false)
            }
            "variable" => Ok(false),
            _ => {
                // XQUF 3.0 §7.13: `The expression is a simple expression. If
                // an operand expression of the expresion is an updating
                // expression, a static error is raised [err:XUST0001].'
                self.simple_only(rest, &format!("as an operand of {head}"))?;
                Ok(false)
            }
        }
    }

    /// A prolog declaration (CL's XQUF-CHECK-DECLARATION): XQUF 3.0 §4.2, a
    /// simple function's body simple, XUST0033 for two category
    /// annotations; XQUF 3.0 §4.3, a variable's value simple and XUST0032
    /// for an %updating or %simple variable; any other declaration's
    /// operands simple (XQUF 3.0 §4.4, the context item declaration).
    fn declaration(&self, decl: &Sx) -> Result<(), ReadError> {
        match decl.head() {
            Some("function") => {
                let annotations = key_value(decl, "annotations");
                refuse_category_annotations(annotations, "a function declaration")?;
                if self.walk(key_value(decl, "body").unwrap_or(&Sx::Nil))? && !annotated(annotations, "updating") {
                    return Err(xust0001("as the body of a simple function"));
                }
                Ok(())
            }
            Some("variable") => {
                let annotations = key_value(decl, "annotations");
                if annotated(annotations, "updating") || annotated(annotations, "simple") {
                    return Err(ReadError { code: "XUST0032".into(), message: "a variable declaration carries an %updating or %simple annotation".into() });
                }
                self.simple_only(decl.items().get(2..).unwrap_or(&[]), "as a variable's value")
            }
            None => Ok(()),
            Some(_) => self.simple_only(decl.items().get(1..).unwrap_or(&[]), "in a prolog declaration"),
        }
    }
}

/// Is CLAUSE a copy modify's copy clause, (:let V := (:xquf-copy S)) (the
/// reader's copy_modify_ir)?
fn is_copy_clause(clause: &Sx) -> bool {
    clause.head() == Some("let") && clause.items().len() == 4 && clause.items()[3].head() == Some("xquf-copy")
}
