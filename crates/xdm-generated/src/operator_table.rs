// Binary operator precedence, for a precedence-climbing parser.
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

/// One binary operator: spelling, the IR head it builds, binding power (higher binds tighter).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BinaryOperator {
    pub spelling: &'static str,
    pub head: &'static str,
    pub power: u8,
    pub left_associative: bool,
}

pub const BINARY_OPERATORS: &[BinaryOperator] = &[
    BinaryOperator { spelling: "or", head: "or", power: 1, left_associative: true },
    BinaryOperator { spelling: "and", head: "and", power: 2, left_associative: true },
    BinaryOperator { spelling: "=", head: "general-eq", power: 3, left_associative: true },
    BinaryOperator { spelling: "!=", head: "general-ne", power: 3, left_associative: true },
    BinaryOperator { spelling: "<", head: "general-lt", power: 3, left_associative: true },
    BinaryOperator { spelling: "<=", head: "general-le", power: 3, left_associative: true },
    BinaryOperator { spelling: ">", head: "general-gt", power: 3, left_associative: true },
    BinaryOperator { spelling: ">=", head: "general-ge", power: 3, left_associative: true },
    BinaryOperator { spelling: "eq", head: "eq", power: 3, left_associative: true },
    BinaryOperator { spelling: "ne", head: "ne", power: 3, left_associative: true },
    BinaryOperator { spelling: "lt", head: "lt", power: 3, left_associative: true },
    BinaryOperator { spelling: "le", head: "le", power: 3, left_associative: true },
    BinaryOperator { spelling: "gt", head: "gt", power: 3, left_associative: true },
    BinaryOperator { spelling: "ge", head: "ge", power: 3, left_associative: true },
    BinaryOperator { spelling: "is", head: "is", power: 3, left_associative: true },
    BinaryOperator { spelling: "<<", head: "precedes", power: 3, left_associative: true },
    BinaryOperator { spelling: ">>", head: "follows", power: 3, left_associative: true },
    BinaryOperator { spelling: "||", head: "concat", power: 4, left_associative: true },
    BinaryOperator { spelling: "to", head: "to", power: 5, left_associative: true },
    BinaryOperator { spelling: "+", head: "add", power: 6, left_associative: true },
    BinaryOperator { spelling: "-", head: "subtract", power: 6, left_associative: true },
    BinaryOperator { spelling: "*", head: "multiply", power: 7, left_associative: true },
    BinaryOperator { spelling: "div", head: "divide", power: 7, left_associative: true },
    BinaryOperator { spelling: "idiv", head: "idiv", power: 7, left_associative: true },
    BinaryOperator { spelling: "mod", head: "mod", power: 7, left_associative: true },
    BinaryOperator { spelling: "union", head: "union", power: 8, left_associative: true },
    BinaryOperator { spelling: "|", head: "union", power: 8, left_associative: true },
    BinaryOperator { spelling: "intersect", head: "intersect", power: 9, left_associative: true },
    BinaryOperator { spelling: "except", head: "except", power: 9, left_associative: true },
    BinaryOperator { spelling: "=>", head: "arrow", power: 14, left_associative: true },
    BinaryOperator { spelling: "!", head: "simple-map", power: 16, left_associative: true },
];

/// Operators spelled with TWO keywords whose right operand is a sequence type: (head, first, second).
pub const TYPE_OPERATORS: &[(&str, &str, &str)] = &[
    ("instance-of", "instance", "of"),
    ("treat-as", "treat", "as"),
    ("castable-as", "castable", "as"),
    ("cast-as", "cast", "as"),
];

/// Binding power of the prefix operators, tighter than every binary operator.
pub const UNARY_POWER: u8 = 15;

/// The binary operator spelled SPELLING, if any.
pub fn binary_operator(spelling: &str) -> Option<&'static BinaryOperator> {
    BINARY_OPERATORS.iter().find(|o| o.spelling == spelling)
}
