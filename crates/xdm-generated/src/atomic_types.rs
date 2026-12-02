// XSD atomic type spine — name, base type, primitive.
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

/// One built-in atomic type: its immediate base (None for the root) and its primitive.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AtomicType {
    pub name: &'static str,
    pub base: Option<&'static str>,
    pub primitive: Option<&'static str>,
}

/// Every declared type, sorted by name.
pub const ATOMIC_TYPES: &[AtomicType] = &[
    AtomicType { name: "ENTITY", base: Some("NCName"), primitive: Some("string") },
    AtomicType { name: "ID", base: Some("NCName"), primitive: Some("string") },
    AtomicType { name: "IDREF", base: Some("NCName"), primitive: Some("string") },
    AtomicType { name: "NCName", base: Some("Name"), primitive: Some("string") },
    AtomicType { name: "NMTOKEN", base: Some("token"), primitive: Some("string") },
    AtomicType { name: "NOTATION", base: Some("anyAtomicType"), primitive: Some("NOTATION") },
    AtomicType { name: "Name", base: Some("token"), primitive: Some("string") },
    AtomicType { name: "QName", base: Some("anyAtomicType"), primitive: Some("QName") },
    AtomicType { name: "anyAtomicType", base: None, primitive: None },
    AtomicType { name: "anyURI", base: Some("anyAtomicType"), primitive: Some("anyURI") },
    AtomicType { name: "base64Binary", base: Some("anyAtomicType"), primitive: Some("base64Binary") },
    AtomicType { name: "boolean", base: Some("anyAtomicType"), primitive: Some("boolean") },
    AtomicType { name: "byte", base: Some("short"), primitive: Some("decimal") },
    AtomicType { name: "date", base: Some("anyAtomicType"), primitive: Some("date") },
    AtomicType { name: "dateTime", base: Some("anyAtomicType"), primitive: Some("dateTime") },
    AtomicType { name: "dateTimeStamp", base: Some("dateTime"), primitive: Some("dateTime") },
    AtomicType { name: "dayTimeDuration", base: Some("duration"), primitive: Some("duration") },
    AtomicType { name: "decimal", base: Some("anyAtomicType"), primitive: Some("decimal") },
    AtomicType { name: "double", base: Some("anyAtomicType"), primitive: Some("double") },
    AtomicType { name: "duration", base: Some("anyAtomicType"), primitive: Some("duration") },
    AtomicType { name: "float", base: Some("anyAtomicType"), primitive: Some("float") },
    AtomicType { name: "gDay", base: Some("anyAtomicType"), primitive: Some("gDay") },
    AtomicType { name: "gMonth", base: Some("anyAtomicType"), primitive: Some("gMonth") },
    AtomicType { name: "gMonthDay", base: Some("anyAtomicType"), primitive: Some("gMonthDay") },
    AtomicType { name: "gYear", base: Some("anyAtomicType"), primitive: Some("gYear") },
    AtomicType { name: "gYearMonth", base: Some("anyAtomicType"), primitive: Some("gYearMonth") },
    AtomicType { name: "hexBinary", base: Some("anyAtomicType"), primitive: Some("hexBinary") },
    AtomicType { name: "int", base: Some("long"), primitive: Some("decimal") },
    AtomicType { name: "integer", base: Some("decimal"), primitive: Some("decimal") },
    AtomicType { name: "language", base: Some("token"), primitive: Some("string") },
    AtomicType { name: "long", base: Some("integer"), primitive: Some("decimal") },
    AtomicType { name: "negativeInteger", base: Some("nonPositiveInteger"), primitive: Some("decimal") },
    AtomicType { name: "nonNegativeInteger", base: Some("integer"), primitive: Some("decimal") },
    AtomicType { name: "nonPositiveInteger", base: Some("integer"), primitive: Some("decimal") },
    AtomicType { name: "normalizedString", base: Some("string"), primitive: Some("string") },
    AtomicType { name: "positiveInteger", base: Some("nonNegativeInteger"), primitive: Some("decimal") },
    AtomicType { name: "short", base: Some("int"), primitive: Some("decimal") },
    AtomicType { name: "string", base: Some("anyAtomicType"), primitive: Some("string") },
    AtomicType { name: "time", base: Some("anyAtomicType"), primitive: Some("time") },
    AtomicType { name: "token", base: Some("normalizedString"), primitive: Some("string") },
    AtomicType { name: "unsignedByte", base: Some("unsignedShort"), primitive: Some("decimal") },
    AtomicType { name: "unsignedInt", base: Some("unsignedLong"), primitive: Some("decimal") },
    AtomicType { name: "unsignedLong", base: Some("nonNegativeInteger"), primitive: Some("decimal") },
    AtomicType { name: "unsignedShort", base: Some("unsignedInt"), primitive: Some("decimal") },
    AtomicType { name: "untypedAtomic", base: Some("anyAtomicType"), primitive: Some("untypedAtomic") },
    AtomicType { name: "yearMonthDuration", base: Some("duration"), primitive: Some("duration") },
];

/// The type named NAME, if declared.
pub fn atomic_type(name: &str) -> Option<&'static AtomicType> {
    ATOMIC_TYPES.iter().find(|t| t.name == name)
}

/// Is NAME the same as, or derived from, ANCESTOR? Walks the emitted base chain.
pub fn is_subtype(name: &str, ancestor: &str) -> bool {
    if name == ancestor {
        return true;
    }
    let mut current = name;
    while let Some(base) = atomic_type(current).and_then(|t| t.base) {
        if base == ancestor {
            return true;
        }
        current = base;
    }
    false
}
