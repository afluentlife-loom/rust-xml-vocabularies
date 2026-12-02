// IR vocabularies — heads, escape classes, operand shapes, on both manifests.
//
// GENERATED — DO NOT EDIT.
//
// Emitted from cl-xml-vocabularies by tools/emit-rust.lisp
//   engine revision : da90b0af
//   emitter version : 6
//
// Both commands are run FROM THE PROJECT ROOT — the
// load is a relative pathname.
// Regenerate:  sbcl --non-interactive --eval '(load "tools/emit-rust.lisp")' --eval '(cl-xml-vocabularies/rust-emit:emit-all)'
// Verify:      sbcl --non-interactive --eval '(load "tools/emit-rust.lisp")' --eval '(cl-xml-vocabularies/rust-emit:check-drift)'

/// How a value produced under a head outlives its evaluation — the door
/// through which it escapes, which decides its region in a compiled stylesheet.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EscapeClass {
    /// The value flows to the parent evaluation and nowhere else; its extent is the parent's.
    None,
    /// Introduces variable bindings whose extent is the form — a frame region; a value bound here outlives the expression that produced it, for exactly the scope.
    Binds,
    /// Closes over bindings into a function item, whose lifetime is arbitrary; the one door that cannot be scoped statically.
    Captures,
    /// Constructs a shareable persistent value (a map or an array) that may be stored, returned and shared structurally.
    Persists,
    /// Writes into a transform-scoped registry or a sink outside the result flow — a result document, a message.
    Registers,
}

/// A strict operand slot: the positions that must themselves be IR.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StrictOperand {
    /// Operand N (1-based) is IR.
    Position(usize),
    /// Operand N is IR when present.
    OptionalPosition(usize),
    /// Every operand is IR.
    RestIr,
    /// Every operand from N on is IR.
    RestIrFrom(usize),
}

/// One head of an IR manifest, with its escape class and operand shape.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IrHead {
    pub name: &'static str,
    /// XPath: the category (`primary`, `path`, `call`, …); XSLT: the kind (`instruction`, `internal`, …).
    pub kind: &'static str,
    pub summary: &'static str,
    pub escape: EscapeClass,
    pub min_operands: usize,
    /// None = any number (`:rest`).
    pub max_operands: Option<usize>,
    pub strict: &'static [StrictOperand],
}

impl IrHead {
    /// The head named NAME in TABLE, if any.
    pub fn find(table: &'static [IrHead], name: &str) -> Option<&'static IrHead> {
        table.iter().find(|h| h.name == name)
    }
}

/// Every core XPath head the engine dispatches on, in manifest order.
pub const XPATH_IR_HEADS: &[IrHead] = &[
    IrHead { name: "literal", kind: "primary", summary: "String / general literal.", escape: EscapeClass::None, min_operands: 1, max_operands: Some(1), strict: &[] },
    IrHead { name: "number", kind: "primary", summary: "Numeric literal.", escape: EscapeClass::None, min_operands: 1, max_operands: Some(1), strict: &[] },
    IrHead { name: "qname-literal", kind: "primary", summary: "QName literal, `#name`.", escape: EscapeClass::None, min_operands: 2, max_operands: Some(2), strict: &[] },
    IrHead { name: "variable", kind: "primary", summary: "Variable reference.", escape: EscapeClass::None, min_operands: 1, max_operands: Some(1), strict: &[] },
    IrHead { name: "context-item", kind: "primary", summary: "The context item, `.`.", escape: EscapeClass::None, min_operands: 0, max_operands: Some(0), strict: &[] },
    IrHead { name: "call", kind: "call", summary: "Function call: (:call NAME . ARGS), NAME a string or (:qfunc prefix local).", escape: EscapeClass::None, min_operands: 1, max_operands: None, strict: &[StrictOperand::RestIrFrom(2)] },
    IrHead { name: "placeholder", kind: "primary", summary: "The `?` argument placeholder of a partial application.", escape: EscapeClass::None, min_operands: 0, max_operands: Some(0), strict: &[] },
    IrHead { name: "keyword-argument", kind: "primary", summary: "A keyword argument of a static call: (:keyword-argument NAME EXPR), NAME the keyword as written.", escape: EscapeClass::None, min_operands: 2, max_operands: Some(2), strict: &[StrictOperand::Position(2)] },
    IrHead { name: "sequence", kind: "primary", summary: "Sequence constructor, `,`.", escape: EscapeClass::None, min_operands: 0, max_operands: None, strict: &[StrictOperand::RestIr] },
    IrHead { name: "xpath-1.0-compat", kind: "stamp", summary: "XSLT backward-compatibility wrapper: selects 1.0 conversion       rules for its whole subtree. Compile-time, scope-rebound —       the pattern other mode flags should follow.", escape: EscapeClass::None, min_operands: 1, max_operands: Some(1), strict: &[StrictOperand::Position(1)] },
    IrHead { name: "in-scope-namespaces", kind: "stamp", summary: "The static context's in-scope namespaces for its whole subtree,       as a prefix→URI alist. Compile-time, scope-rebound — the same       shape as :xpath-1.0-compat above, for the same reason: which       namespaces a name test resolves against is a property of WHERE       THE EXPRESSION WAS WRITTEN, and nothing at evaluation time can       recover that. An XSLT stylesheet may bind a prefix differently       on two elements; the expressions on them are then two different       expressions that happen to share a spelling.", escape: EscapeClass::None, min_operands: 2, max_operands: Some(2), strict: &[StrictOperand::Position(2)] },
    IrHead { name: "default-collation", kind: "stamp", summary: "The static context's DEFAULT COLLATION for its whole subtree       (XPath 3.1 §2.1.1) — the URI string comparisons, and F&O       functions with an absent $collation argument, compare under.       Same compile-time, scope-rebound shape as the two stamps above:       the XSLT compiler emits it from the nearest [xsl:]default-       collation attribute (XSLT 3.0 §3.4 @collation-attribute), the XQueryX translator from       a module's DefaultCollationDecl (XQuery 3.1 §4.4). Absent at       evaluation time means codepoint, which is also what the stamp       carries when a stylesheet declares nothing — so bare XPath and       an undeclared stylesheet agree by construction.", escape: EscapeClass::None, min_operands: 2, max_operands: Some(2), strict: &[StrictOperand::Position(2)] },
    IrHead { name: "static-base-uri", kind: "stamp", summary: "The static context's STATIC BASE URI for its whole subtree       (XPath 3.1 §2.1.1) — what fn:static-base-uri answers and a       one-argument fn:resolve-uri, fn:doc and document() resolve a       relative reference against. The XSLT compiler emits it only       where an xml:base attribute on the expression's element or a       stylesheet ancestor makes that base differ from the module's       own (XSLT 3.0 §5.8, XML Base); absent, the runtime's module       base stands, so an undeclared stylesheet allocates nothing.", escape: EscapeClass::None, min_operands: 2, max_operands: Some(2), strict: &[StrictOperand::Position(2)] },
    IrHead { name: "default-element-namespace", kind: "stamp", summary: "The static context's default element/type namespace for its       whole subtree — the URI an unprefixed ELEMENT or TYPE node test       resolves against. Attributes are unaffected by this,       unconditionally, whether or not a default is declared. Same       compile-time, scope-rebound shape as the two stamps above, and       the same reason: which namespace an unprefixed step resolves       against is a property of WHERE the expression was written.        Absence of a BINDING at evaluation time (the dynamic variable's       unbound default, NIL) means no host resolved a value — bare       XPath with no XSLT compile context — and preserves this engine's       long-standing leniency there (unprefixed element steps match any       namespace). An XSLT-compiled expression ALWAYS carries this       stamp, with a definite value, even the empty string for       \"declared nowhere in scope\": XSLT's static context has an       answer either way, unlike bare XPath's.", escape: EscapeClass::None, min_operands: 2, max_operands: Some(2), strict: &[StrictOperand::Position(2)] },
    IrHead { name: "+", kind: "arithmetic", summary: "Addition.", escape: EscapeClass::None, min_operands: 2, max_operands: Some(2), strict: &[StrictOperand::Position(1), StrictOperand::Position(2)] },
    IrHead { name: "-", kind: "arithmetic", summary: "Subtraction, or unary minus when unary.", escape: EscapeClass::None, min_operands: 2, max_operands: Some(2), strict: &[StrictOperand::Position(1), StrictOperand::Position(2)] },
    IrHead { name: "neg", kind: "arithmetic", summary: "Unary negation.", escape: EscapeClass::None, min_operands: 1, max_operands: Some(1), strict: &[StrictOperand::Position(1)] },
    IrHead { name: "pos", kind: "arithmetic", summary: "Unary plus, `+A`. Numeric operands only (B.2).", escape: EscapeClass::None, min_operands: 1, max_operands: Some(1), strict: &[StrictOperand::Position(1)] },
    IrHead { name: "*", kind: "arithmetic", summary: "Multiplication.", escape: EscapeClass::None, min_operands: 2, max_operands: Some(2), strict: &[StrictOperand::Position(1), StrictOperand::Position(2)] },
    IrHead { name: "div", kind: "arithmetic", summary: "Division.", escape: EscapeClass::None, min_operands: 2, max_operands: Some(2), strict: &[StrictOperand::Position(1), StrictOperand::Position(2)] },
    IrHead { name: "idiv", kind: "arithmetic", summary: "Integer division.", escape: EscapeClass::None, min_operands: 2, max_operands: Some(2), strict: &[StrictOperand::Position(1), StrictOperand::Position(2)] },
    IrHead { name: "mod", kind: "arithmetic", summary: "Modulus.", escape: EscapeClass::None, min_operands: 2, max_operands: Some(2), strict: &[StrictOperand::Position(1), StrictOperand::Position(2)] },
    IrHead { name: "=", kind: "general-comparison", summary: "General equality.", escape: EscapeClass::None, min_operands: 2, max_operands: Some(2), strict: &[StrictOperand::Position(1), StrictOperand::Position(2)] },
    IrHead { name: "/=", kind: "general-comparison", summary: "General inequality.", escape: EscapeClass::None, min_operands: 2, max_operands: Some(2), strict: &[StrictOperand::Position(1), StrictOperand::Position(2)] },
    IrHead { name: "<", kind: "general-comparison", summary: "General less-than.", escape: EscapeClass::None, min_operands: 2, max_operands: Some(2), strict: &[StrictOperand::Position(1), StrictOperand::Position(2)] },
    IrHead { name: "<=", kind: "general-comparison", summary: "General less-or-equal.", escape: EscapeClass::None, min_operands: 2, max_operands: Some(2), strict: &[StrictOperand::Position(1), StrictOperand::Position(2)] },
    IrHead { name: ">", kind: "general-comparison", summary: "General greater-than.", escape: EscapeClass::None, min_operands: 2, max_operands: Some(2), strict: &[StrictOperand::Position(1), StrictOperand::Position(2)] },
    IrHead { name: ">=", kind: "general-comparison", summary: "General greater-or-equal.", escape: EscapeClass::None, min_operands: 2, max_operands: Some(2), strict: &[StrictOperand::Position(1), StrictOperand::Position(2)] },
    IrHead { name: "eq", kind: "value-comparison", summary: "Value equality.", escape: EscapeClass::None, min_operands: 2, max_operands: Some(2), strict: &[StrictOperand::Position(1), StrictOperand::Position(2)] },
    IrHead { name: "ne", kind: "value-comparison", summary: "Value inequality.", escape: EscapeClass::None, min_operands: 2, max_operands: Some(2), strict: &[StrictOperand::Position(1), StrictOperand::Position(2)] },
    IrHead { name: "lt", kind: "value-comparison", summary: "Value less-than.", escape: EscapeClass::None, min_operands: 2, max_operands: Some(2), strict: &[StrictOperand::Position(1), StrictOperand::Position(2)] },
    IrHead { name: "le", kind: "value-comparison", summary: "Value less-or-equal.", escape: EscapeClass::None, min_operands: 2, max_operands: Some(2), strict: &[StrictOperand::Position(1), StrictOperand::Position(2)] },
    IrHead { name: "gt", kind: "value-comparison", summary: "Value greater-than.", escape: EscapeClass::None, min_operands: 2, max_operands: Some(2), strict: &[StrictOperand::Position(1), StrictOperand::Position(2)] },
    IrHead { name: "ge", kind: "value-comparison", summary: "Value greater-or-equal.", escape: EscapeClass::None, min_operands: 2, max_operands: Some(2), strict: &[StrictOperand::Position(1), StrictOperand::Position(2)] },
    IrHead { name: "is", kind: "node-comparison", summary: "Node identity.", escape: EscapeClass::None, min_operands: 2, max_operands: Some(2), strict: &[StrictOperand::Position(1), StrictOperand::Position(2)] },
    IrHead { name: "precedes", kind: "node-comparison", summary: "Document-order precedes.", escape: EscapeClass::None, min_operands: 2, max_operands: Some(2), strict: &[StrictOperand::Position(1), StrictOperand::Position(2)] },
    IrHead { name: "follows", kind: "node-comparison", summary: "Document-order follows.", escape: EscapeClass::None, min_operands: 2, max_operands: Some(2), strict: &[StrictOperand::Position(1), StrictOperand::Position(2)] },
    IrHead { name: "is-not", kind: "node-comparison", summary: "Node non-identity, `is-not`.", escape: EscapeClass::None, min_operands: 2, max_operands: Some(2), strict: &[StrictOperand::Position(1), StrictOperand::Position(2)] },
    IrHead { name: "precedes-or-is", kind: "node-comparison", summary: "Document-order precedes, or the same node.", escape: EscapeClass::None, min_operands: 2, max_operands: Some(2), strict: &[StrictOperand::Position(1), StrictOperand::Position(2)] },
    IrHead { name: "follows-or-is", kind: "node-comparison", summary: "Document-order follows, or the same node.", escape: EscapeClass::None, min_operands: 2, max_operands: Some(2), strict: &[StrictOperand::Position(1), StrictOperand::Position(2)] },
    IrHead { name: "and", kind: "logical", summary: "Logical and, short-circuit on EBV.", escape: EscapeClass::None, min_operands: 2, max_operands: Some(2), strict: &[StrictOperand::Position(1), StrictOperand::Position(2)] },
    IrHead { name: "or", kind: "logical", summary: "Logical or, short-circuit on EBV.", escape: EscapeClass::None, min_operands: 2, max_operands: Some(2), strict: &[StrictOperand::Position(1), StrictOperand::Position(2)] },
    IrHead { name: "if", kind: "control", summary: "Conditional; only the selected branch evaluates.", escape: EscapeClass::None, min_operands: 3, max_operands: Some(3), strict: &[StrictOperand::Position(1), StrictOperand::Position(2), StrictOperand::Position(3)] },
    IrHead { name: "to", kind: "sequence-op", summary: "Range expression.", escape: EscapeClass::None, min_operands: 2, max_operands: Some(2), strict: &[StrictOperand::Position(1), StrictOperand::Position(2)] },
    IrHead { name: "for", kind: "binding", summary: "For expression (XPath 2.0 §3.7).", escape: EscapeClass::Binds, min_operands: 2, max_operands: Some(2), strict: &[StrictOperand::Position(2)] },
    IrHead { name: "let", kind: "binding", summary: "Let expression (§3.10).", escape: EscapeClass::Binds, min_operands: 2, max_operands: Some(2), strict: &[StrictOperand::Position(2)] },
    IrHead { name: "some", kind: "binding", summary: "Existential quantifier (XPath 2.0 §3.9 @some).", escape: EscapeClass::Binds, min_operands: 2, max_operands: Some(2), strict: &[StrictOperand::Position(2)] },
    IrHead { name: "every", kind: "binding", summary: "Universal quantifier (XPath 2.0 §3.9 @every).", escape: EscapeClass::Binds, min_operands: 2, max_operands: Some(2), strict: &[StrictOperand::Position(2)] },
    IrHead { name: "cast", kind: "type", summary: "cast as.", escape: EscapeClass::None, min_operands: 2, max_operands: Some(2), strict: &[StrictOperand::Position(1)] },
    IrHead { name: "castable", kind: "type", summary: "castable as.", escape: EscapeClass::None, min_operands: 2, max_operands: Some(2), strict: &[StrictOperand::Position(1)] },
    IrHead { name: "treat", kind: "type", summary: "treat as.", escape: EscapeClass::None, min_operands: 2, max_operands: Some(2), strict: &[StrictOperand::Position(1)] },
    IrHead { name: "coerce", kind: "type", summary: "coerce as (XPath 4.0).", escape: EscapeClass::None, min_operands: 2, max_operands: Some(2), strict: &[StrictOperand::Position(1)] },
    IrHead { name: "instance-of", kind: "type", summary: "instance of.", escape: EscapeClass::None, min_operands: 2, max_operands: Some(2), strict: &[StrictOperand::Position(1)] },
    IrHead { name: "union", kind: "sequence-op", summary: "union / `|`.", escape: EscapeClass::None, min_operands: 2, max_operands: Some(2), strict: &[StrictOperand::Position(1), StrictOperand::Position(2)] },
    IrHead { name: "intersect", kind: "sequence-op", summary: "intersect.", escape: EscapeClass::None, min_operands: 2, max_operands: Some(2), strict: &[StrictOperand::Position(1), StrictOperand::Position(2)] },
    IrHead { name: "except", kind: "sequence-op", summary: "except.", escape: EscapeClass::None, min_operands: 2, max_operands: Some(2), strict: &[StrictOperand::Position(1), StrictOperand::Position(2)] },
    IrHead { name: "path", kind: "path", summary: "Path expression; steps in the tail.", escape: EscapeClass::None, min_operands: 0, max_operands: None, strict: &[] },
    IrHead { name: "filter", kind: "path", summary: "Filter / predicate application.", escape: EscapeClass::None, min_operands: 1, max_operands: None, strict: &[StrictOperand::Position(1)] },
    IrHead { name: "attribute", kind: "path", summary: "Abbreviated attribute step, `@x`.", escape: EscapeClass::None, min_operands: 1, max_operands: None, strict: &[] },
    IrHead { name: "inline-fn", kind: "hof", summary: "Inline function expression.", escape: EscapeClass::Captures, min_operands: 3, max_operands: Some(5), strict: &[StrictOperand::Position(3)] },
    IrHead { name: "named-fn-ref", kind: "hof", summary: "Named function reference, `f#n`.", escape: EscapeClass::Captures, min_operands: 2, max_operands: Some(2), strict: &[] },
    IrHead { name: "string-concat", kind: "operator", summary: "String concatenation, `||`.", escape: EscapeClass::None, min_operands: 2, max_operands: Some(2), strict: &[StrictOperand::Position(1), StrictOperand::Position(2)] },
    IrHead { name: "simple-map", kind: "operator", summary: "Simple map, `!`.", escape: EscapeClass::None, min_operands: 2, max_operands: Some(2), strict: &[StrictOperand::Position(1), StrictOperand::Position(2)] },
    IrHead { name: "pipeline", kind: "operator", summary: "Pipeline, `->`: (:pipeline LEFT RIGHT).", escape: EscapeClass::None, min_operands: 2, max_operands: Some(2), strict: &[StrictOperand::Position(1), StrictOperand::Position(2)] },
    IrHead { name: "but-with", kind: "operator", summary: "Record update, `but with`: (:but-with RECORD CHANGES).", escape: EscapeClass::None, min_operands: 2, max_operands: Some(2), strict: &[StrictOperand::Position(1), StrictOperand::Position(2)] },
    IrHead { name: "map-ctor", kind: "constructor", summary: "map { … }.", escape: EscapeClass::Persists, min_operands: 0, max_operands: None, strict: &[] },
    IrHead { name: "square-array", kind: "constructor", summary: "[ … ] — one member per expression.", escape: EscapeClass::Persists, min_operands: 0, max_operands: None, strict: &[StrictOperand::RestIr] },
    IrHead { name: "curly-array", kind: "constructor", summary: "array { … } — members are the flattened items.", escape: EscapeClass::Persists, min_operands: 1, max_operands: Some(1), strict: &[StrictOperand::Position(1)] },
    IrHead { name: "child", kind: "axis", summary: "child::", escape: EscapeClass::None, min_operands: 1, max_operands: None, strict: &[] },
    IrHead { name: "descendant", kind: "axis", summary: "descendant::", escape: EscapeClass::None, min_operands: 1, max_operands: None, strict: &[] },
    IrHead { name: "descendant-or-self", kind: "axis", summary: "descendant-or-self::", escape: EscapeClass::None, min_operands: 1, max_operands: None, strict: &[] },
    IrHead { name: "parent", kind: "axis", summary: "parent::", escape: EscapeClass::None, min_operands: 1, max_operands: None, strict: &[] },
    IrHead { name: "ancestor", kind: "axis", summary: "ancestor::", escape: EscapeClass::None, min_operands: 1, max_operands: None, strict: &[] },
    IrHead { name: "ancestor-or-self", kind: "axis", summary: "ancestor-or-self::", escape: EscapeClass::None, min_operands: 1, max_operands: None, strict: &[] },
    IrHead { name: "following-sibling", kind: "axis", summary: "following-sibling::", escape: EscapeClass::None, min_operands: 1, max_operands: None, strict: &[] },
    IrHead { name: "preceding-sibling", kind: "axis", summary: "preceding-sibling::", escape: EscapeClass::None, min_operands: 1, max_operands: None, strict: &[] },
    IrHead { name: "following", kind: "axis", summary: "following::", escape: EscapeClass::None, min_operands: 1, max_operands: None, strict: &[] },
    IrHead { name: "preceding", kind: "axis", summary: "preceding::", escape: EscapeClass::None, min_operands: 1, max_operands: None, strict: &[] },
    IrHead { name: "self", kind: "axis", summary: "self::", escape: EscapeClass::None, min_operands: 1, max_operands: None, strict: &[] },
    IrHead { name: "namespace", kind: "axis", summary: "namespace:: — dispatched; navigator is a stub.", escape: EscapeClass::None, min_operands: 1, max_operands: None, strict: &[] },
    IrHead { name: "item", kind: "axis", summary: "item:: — 4.0 only.", escape: EscapeClass::None, min_operands: 1, max_operands: None, strict: &[] },
];

/// Every XSLT instruction head, in manifest order.
pub const XSLT_IR_HEADS: &[IrHead] = &[
    IrHead { name: "text", kind: "instruction", summary: "Literal text; one-segment text value template.", escape: EscapeClass::None, min_operands: 1, max_operands: Some(1), strict: &[] },
    IrHead { name: "tvt", kind: "instruction", summary: "Text value template (XSLT 3.0 §5.8): segments alternate strings and (:expr ir).", escape: EscapeClass::None, min_operands: 0, max_operands: None, strict: &[] },
    IrHead { name: "value-of", kind: "instruction", summary: "xsl:value-of with @select.", escape: EscapeClass::None, min_operands: 2, max_operands: Some(2), strict: &[StrictOperand::OptionalPosition(1)] },
    IrHead { name: "value-of-body", kind: "instruction", summary: "xsl:value-of over a sequence constructor (§5.5.3, no @select).", escape: EscapeClass::None, min_operands: 1, max_operands: Some(2), strict: &[] },
    IrHead { name: "disable-escaping", kind: "instruction", summary: "xsl:text / xsl:value-of with disable-output-escaping=yes (§26.2): the one inner instruction, its text marked.", escape: EscapeClass::None, min_operands: 1, max_operands: Some(1), strict: &[] },
    IrHead { name: "cdata", kind: "instruction", summary: "xsl:text / xsl:value-of with an XSLT 4.0 cdata attribute (spec:xslt-40#generating-cdata “Generating CDATA Sections”): its AVT (NIL for yes), the one inner instruction, its text a CDATA request.", escape: EscapeClass::None, min_operands: 2, max_operands: Some(2), strict: &[] },
    IrHead { name: "xsl-sequence", kind: "instruction", summary: "xsl:sequence.", escape: EscapeClass::None, min_operands: 1, max_operands: Some(1), strict: &[StrictOperand::Position(1)] },
    IrHead { name: "xsl-sequence-as", kind: "instruction", summary: "xsl:sequence with an XSLT 4.0 as attribute (spec:xslt-40#constructing-sequences “The xsl:sequence Instruction”): the sequence type, the body (the select's (:xsl-sequence ir) or the sequence constructor); its result coerced.", escape: EscapeClass::None, min_operands: 2, max_operands: Some(2), strict: &[] },
    IrHead { name: "sequence", kind: "instruction", summary: "A sequence constructor group.", escape: EscapeClass::None, min_operands: 0, max_operands: None, strict: &[] },
    IrHead { name: "fork", kind: "instruction", summary: "xsl:fork (§16.1); unstreamed, a sequence.", escape: EscapeClass::None, min_operands: 0, max_operands: None, strict: &[] },
    IrHead { name: "apply-templates", kind: "instruction", summary: "xsl:apply-templates.", escape: EscapeClass::Binds, min_operands: 4, max_operands: Some(4), strict: &[StrictOperand::OptionalPosition(1)] },
    IrHead { name: "apply-imports", kind: "instruction", summary: "xsl:apply-imports.", escape: EscapeClass::Binds, min_operands: 1, max_operands: Some(2), strict: &[] },
    IrHead { name: "next-match", kind: "instruction", summary: "xsl:next-match.", escape: EscapeClass::Binds, min_operands: 1, max_operands: Some(2), strict: &[] },
    IrHead { name: "call-template", kind: "instruction", summary: "xsl:call-template.", escape: EscapeClass::Binds, min_operands: 2, max_operands: Some(2), strict: &[] },
    IrHead { name: "template-param", kind: "internal", summary: "xsl:param marker split off at compile time; reaching the executor is an internal error.", escape: EscapeClass::Binds, min_operands: 5, max_operands: Some(5), strict: &[] },
    IrHead { name: "copy", kind: "instruction", summary: "xsl:copy (shallow).", escape: EscapeClass::None, min_operands: 3, max_operands: None, strict: &[StrictOperand::OptionalPosition(3)] },
    IrHead { name: "copy-of", kind: "instruction", summary: "xsl:copy-of (deep).", escape: EscapeClass::None, min_operands: 1, max_operands: None, strict: &[StrictOperand::Position(1)] },
    IrHead { name: "literal-result-element", kind: "instruction", summary: "A literal result element with its attributes and children.", escape: EscapeClass::None, min_operands: 5, max_operands: None, strict: &[] },
    IrHead { name: "xsl-element", kind: "instruction", summary: "xsl:element.", escape: EscapeClass::None, min_operands: 2, max_operands: None, strict: &[] },
    IrHead { name: "xsl-attribute", kind: "instruction", summary: "xsl:attribute.", escape: EscapeClass::None, min_operands: 0, max_operands: None, strict: &[] },
    IrHead { name: "xsl-comment", kind: "instruction", summary: "xsl:comment.", escape: EscapeClass::None, min_operands: 0, max_operands: None, strict: &[] },
    IrHead { name: "xsl-pi", kind: "instruction", summary: "xsl:processing-instruction.", escape: EscapeClass::None, min_operands: 0, max_operands: None, strict: &[] },
    IrHead { name: "xsl-namespace", kind: "instruction", summary: "xsl:namespace.", escape: EscapeClass::None, min_operands: 0, max_operands: None, strict: &[] },
    IrHead { name: "document", kind: "instruction", summary: "xsl:document.", escape: EscapeClass::None, min_operands: 1, max_operands: None, strict: &[] },
    IrHead { name: "map", kind: "instruction", summary: "xsl:map.", escape: EscapeClass::Persists, min_operands: 1, max_operands: Some(2), strict: &[StrictOperand::Position(2)] },
    IrHead { name: "map-entry", kind: "instruction", summary: "xsl:map-entry.", escape: EscapeClass::Persists, min_operands: 0, max_operands: None, strict: &[] },
    IrHead { name: "array", kind: "instruction", summary: "xsl:array (spec:xslt-40#array-construction “Array Construction”): for-each, select, body.", escape: EscapeClass::Persists, min_operands: 3, max_operands: Some(3), strict: &[StrictOperand::OptionalPosition(1), StrictOperand::OptionalPosition(2)] },
    IrHead { name: "array-member", kind: "instruction", summary: "xsl:array-member (spec:xslt-40#array-construction “Array Construction”): select, body; a JNode.", escape: EscapeClass::Persists, min_operands: 2, max_operands: Some(2), strict: &[StrictOperand::OptionalPosition(1)] },
    IrHead { name: "if", kind: "instruction", summary: "xsl:if.", escape: EscapeClass::None, min_operands: 2, max_operands: Some(2), strict: &[StrictOperand::Position(1)] },
    IrHead { name: "choose", kind: "instruction", summary: "xsl:choose with its when/otherwise arms.", escape: EscapeClass::None, min_operands: 0, max_operands: None, strict: &[] },
    IrHead { name: "switch", kind: "instruction", summary: "xsl:switch (spec:xslt-40#xsl-switch “Conditional Processing with xsl:switch”): selector, collation, xsl:choose's arms.", escape: EscapeClass::None, min_operands: 2, max_operands: None, strict: &[StrictOperand::Position(1)] },
    IrHead { name: "for-each", kind: "instruction", summary: "xsl:for-each.", escape: EscapeClass::None, min_operands: 3, max_operands: Some(3), strict: &[StrictOperand::Position(1)] },
    IrHead { name: "for-each-group", kind: "instruction", summary: "xsl:for-each-group.", escape: EscapeClass::None, min_operands: 5, max_operands: None, strict: &[StrictOperand::Position(1)] },
    IrHead { name: "perform-sort", kind: "instruction", summary: "xsl:perform-sort.", escape: EscapeClass::None, min_operands: 3, max_operands: Some(3), strict: &[StrictOperand::OptionalPosition(1)] },
    IrHead { name: "merge", kind: "instruction", summary: "xsl:merge (§15): merge sources, keys, and the xsl:merge-action.", escape: EscapeClass::None, min_operands: 3, max_operands: Some(3), strict: &[] },
    IrHead { name: "iterate", kind: "instruction", summary: "xsl:iterate (§14.1).", escape: EscapeClass::Binds, min_operands: 4, max_operands: Some(4), strict: &[StrictOperand::Position(1)] },
    IrHead { name: "break", kind: "instruction", summary: "xsl:break.", escape: EscapeClass::None, min_operands: 0, max_operands: Some(1), strict: &[] },
    IrHead { name: "next-iteration", kind: "instruction", summary: "xsl:next-iteration.", escape: EscapeClass::Binds, min_operands: 1, max_operands: Some(1), strict: &[] },
    IrHead { name: "try", kind: "instruction", summary: "xsl:try / xsl:catch (§6.4).", escape: EscapeClass::None, min_operands: 3, max_operands: Some(3), strict: &[] },
    IrHead { name: "where-populated", kind: "instruction", summary: "xsl:where-populated.", escape: EscapeClass::None, min_operands: 1, max_operands: Some(1), strict: &[] },
    IrHead { name: "conditional-content", kind: "instruction", summary: "xsl:on-empty / xsl:on-non-empty host (§10.3.1); its arms are the two heads below.", escape: EscapeClass::None, min_operands: 0, max_operands: None, strict: &[] },
    IrHead { name: "on-empty", kind: "conditional-content-arm", summary: "xsl:on-empty, held inside :conditional-content; never dispatched at top level.", escape: EscapeClass::None, min_operands: 2, max_operands: Some(2), strict: &[StrictOperand::OptionalPosition(1)] },
    IrHead { name: "on-non-empty", kind: "conditional-content-arm", summary: "xsl:on-non-empty, held inside :conditional-content; never dispatched at top level.", escape: EscapeClass::None, min_operands: 2, max_operands: Some(2), strict: &[StrictOperand::OptionalPosition(1)] },
    IrHead { name: "variable", kind: "instruction", summary: "xsl:variable; scoped by execute-body across siblings.", escape: EscapeClass::Binds, min_operands: 2, max_operands: None, strict: &[] },
    IrHead { name: "evaluate", kind: "instruction", summary: "xsl:evaluate (§10.4).", escape: EscapeClass::Binds, min_operands: 0, max_operands: None, strict: &[] },
    IrHead { name: "xsl-number", kind: "instruction", summary: "xsl:number.", escape: EscapeClass::None, min_operands: 5, max_operands: None, strict: &[StrictOperand::OptionalPosition(1), StrictOperand::OptionalPosition(2)] },
    IrHead { name: "analyze-string", kind: "instruction", summary: "xsl:analyze-string.", escape: EscapeClass::None, min_operands: 5, max_operands: Some(6), strict: &[StrictOperand::Position(1)] },
    IrHead { name: "xsl-message", kind: "instruction", summary: "xsl:message.", escape: EscapeClass::Registers, min_operands: 4, max_operands: Some(4), strict: &[StrictOperand::OptionalPosition(1)] },
    IrHead { name: "xsl-assert", kind: "instruction", summary: "xsl:assert.", escape: EscapeClass::None, min_operands: 4, max_operands: Some(4), strict: &[StrictOperand::Position(1), StrictOperand::OptionalPosition(2)] },
    IrHead { name: "result-document", kind: "instruction", summary: "xsl:result-document (§25).", escape: EscapeClass::Registers, min_operands: 4, max_operands: None, strict: &[] },
    IrHead { name: "source-document", kind: "instruction", summary: "xsl:source-document (§18.1).", escape: EscapeClass::None, min_operands: 2, max_operands: None, strict: &[] },
    IrHead { name: "schema-role", kind: "instruction", summary: "An element with [xsl:]schema-role (spec:xslt-40#multiple-schemas “Multiple Schemas”): its SCHEMA-ROLE-SCOPE, the one inner instruction, run with that role's schemas in scope.", escape: EscapeClass::None, min_operands: 2, max_operands: Some(2), strict: &[] },
    IrHead { name: "extension-instruction-unavailable", kind: "instruction", summary: "An unimplemented extension instruction with no xsl:fallback; XTDE1450 at run time (§23.1).", escape: EscapeClass::None, min_operands: 0, max_operands: None, strict: &[] },
];

/// The operand FORMS XSLT heads carry (`(:xpath …)`, `(:sort …)` …), with their shapes.
pub const XSLT_OPERAND_FORMS: &[(&str, usize, Option<usize>, &[StrictOperand])] = &[
    ("xpath", 1, Some(1), &[StrictOperand::Position(1)]),
    ("expr", 1, Some(1), &[StrictOperand::Position(1)]),
    ("rtf", 1, Some(2), &[]),
    ("body", 0, None, &[]),
    ("sort", 1, None, &[]),
    ("sort-body", 0, None, &[]),
    ("when", 2, Some(2), &[StrictOperand::Position(1)]),
    ("otherwise", 1, Some(1), &[]),
    ("catch", 2, Some(2), &[]),
    ("attribute-constant", 3, Some(3), &[]),
    ("attribute-avt", 3, Some(4), &[]),
];
