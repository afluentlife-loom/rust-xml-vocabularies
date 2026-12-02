// W3C spec error codes — the shared code space.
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

/// One W3C error code the engine declares.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SpecCode {
    pub code: &'static str,
    /// The spec family the code belongs to (`fo`, `xp`, `xt`, …).
    pub family: &'static str,
    pub gloss: &'static str,
}

/// Every code, sorted; the kernel's own errors must name one of these.
pub const SPEC_CODES: &[SpecCode] = &[
    SpecCode { code: "CXSR0001", family: "cx", gloss: "Under *STRICT-READINGS*, a schema holding an XSD 1.1 assertion (xs:assert or xs:assertion), which this processor does not evaluate, is refused (DOM:+SKIPPED-REC-FEATURES+ :xsd-assertions)." },
    SpecCode { code: "CXSR0002", family: "cx", gloss: "Under *STRICT-READINGS*, a schema holding an identity constraint (xs:unique, xs:key, xs:keyref) whose selector or field is outside the restricted XPath of XSD 1.1 Part 1 §3.11.6, or names an unresolved prefix or refer, or a refer that names no key or unique, is refused (DOM:+SKIPPED-REC-FEATURES+ :xsd-identity-constraint-paths)." },
    SpecCode { code: "CXSR0003", family: "cx", gloss: "Under *STRICT-READINGS*, a schema holding an identity constraint (xs:unique, xs:key, xs:keyref) whose selector or field has a step in the xmlns namespace, which selects nothing, is refused (DOM:+SKIPPED-REC-FEATURES+ :xsd-identity-constraint-xmlns-steps)." },
    SpecCode { code: "FOAP0001", family: "fo", gloss: "fn:apply supplied the wrong number of arguments." },
    SpecCode { code: "FOAR0001", family: "fo", gloss: "Division by zero (exact-typed operands)." },
    SpecCode { code: "FOAR0002", family: "fo", gloss: "Numeric operation overflow or underflow." },
    SpecCode { code: "FOAY0001", family: "fo", gloss: "Array index out of bounds." },
    SpecCode { code: "FOAY0002", family: "fo", gloss: "Negative array length requested." },
    SpecCode { code: "FOCA0002", family: "fo", gloss: "Invalid lexical value: a value has the lexical form of neither a QName nor a URI where one is required (fn:QName, fn:resolve-QName), OR a float/double NaN/INF/-INF is cast to xs:decimal or to the xs:integer family (F&O 18.1.2.3, 18.1.2.4)." },
    SpecCode { code: "FOCA0005", family: "fo", gloss: "NaN supplied as a float/double value in a context that forbids it." },
    SpecCode { code: "FOCH0001", family: "fo", gloss: "Codepoint not valid." },
    SpecCode { code: "FOCH0002", family: "fo", gloss: "Unsupported collation." },
    SpecCode { code: "FOCH0003", family: "fo", gloss: "Unsupported normalization form." },
    SpecCode { code: "FOCH0005", family: "fo", gloss: "Raised by fn:char if the supplied character name is not recognized, or if it represents a codepoint that is not a permitted character." },
    SpecCode { code: "FOCV0001", family: "fo", gloss: "CSV data does not conform to the required grammar (F&O 4.0)." },
    SpecCode { code: "FOCV0002", family: "fo", gloss: "A CSV separator, quote character or comment marker is not one character, is a newline, or has two roles (F&O 4.0)." },
    SpecCode { code: "FOCV0004", family: "fo", gloss: "A column name passed to a parsed CSV's get function is not in its column index (F&O 4.0)." },
    SpecCode { code: "FODC0001", family: "fo", gloss: "No context document: fn:id, fn:idref or fn:element-with-id given a node whose tree's root is not a document node." },
    SpecCode { code: "FODC0002", family: "fo", gloss: "Error retrieving a resource." },
    SpecCode { code: "FODC0005", family: "fo", gloss: "Raised (optionally) by fn:doc and fn:doc-available if the argument is not a valid URI reference." },
    SpecCode { code: "FODC0006", family: "fo", gloss: "String passed to fn:parse-xml is not well-formed." },
    SpecCode { code: "FODC0007", family: "fo", gloss: "Raised by fn:parse-xml if DTD validation is requested and the supplied string has no DTD or is not valid against the DTD (and by fn:doc and fn:document likewise, F&O 4.0)." },
    SpecCode { code: "FODC0008", family: "fo", gloss: "Raised when the xsd-validation option to fn:parse-xml is supplied, and the value is not one of the permitted values; for example if the option type Q{U}NNN is used, and Q{U}NNN does not identify a type in the static context." },
    SpecCode { code: "FODC0011", family: "fo", gloss: "String passed to fn:parse-html is not a well-formed HTML document (F&O 4.0)." },
    SpecCode { code: "FODC0013", family: "fo", gloss: "Raised when the options supplied to functions such as fn:doc or fn:parse-xml request features that are not available, for example DTD validation or XInclude processing." },
    SpecCode { code: "FODC0014", family: "fo", gloss: "Raised by fn:parse-xml if XSD validation is requested and the XML document represented by the supplied string is not valid against the relevant XSD schema (and by fn:doc likewise, F&O 4.0)." },
    SpecCode { code: "FODC0015", family: "fo", gloss: "Unable to compile schema for fn:xsd-validator (F&O 4.0)." },
    SpecCode { code: "FODC0016", family: "fo", gloss: "Raised by (for example) fn:doc and fn:parse-xml if external resources are required (such as external entities) and the trust-external option is not set to true." },
    SpecCode { code: "FODF1280", family: "fo", gloss: "Unknown decimal format name." },
    SpecCode { code: "FODF1290", family: "fo", gloss: "This error is raised if a decimal format value supplied to fn:format-number is not valid for the associated property, or if the properties of the decimal format resulting from a supplied map do not have distinct values (F&O 4.0)." },
    SpecCode { code: "FODF1310", family: "fo", gloss: "Invalid fn:format-number picture string." },
    SpecCode { code: "FODT0001", family: "fo", gloss: "Overflow/underflow in date/time arithmetic." },
    SpecCode { code: "FODT0002", family: "fo", gloss: "Overflow/underflow in duration arithmetic." },
    SpecCode { code: "FODT0003", family: "fo", gloss: "Invalid timezone value." },
    SpecCode { code: "FODT0004", family: "fo", gloss: "No timezone data available for the given date/time and place (F&O 4.0, fn:civil-timezone)." },
    SpecCode { code: "FODT0005", family: "fo", gloss: "Invalid combination of date/time fields (F&O 4.0, fn:build-dateTime)." },
    SpecCode { code: "FOER0000", family: "fo", gloss: "Unidentified error (fn:error with no arguments)." },
    SpecCode { code: "FOFD1340", family: "fo", gloss: "Invalid date/time formatting picture string." },
    SpecCode { code: "FOFD1350", family: "fo", gloss: "Component specifier not available in picture." },
    SpecCode { code: "FOHA0001", family: "fo", gloss: "Unknown hash algorithm: not one the implementation supports (F&O 4.0)." },
    SpecCode { code: "FOJS0001", family: "fo", gloss: "JSON syntax error." },
    SpecCode { code: "FOJS0003", family: "fo", gloss: "Duplicate key in JSON, with duplicates=reject." },
    SpecCode { code: "FOJS0005", family: "fo", gloss: "Invalid option for a JSON function." },
    SpecCode { code: "FOJS0006", family: "fo", gloss: "Invalid XML representation of JSON." },
    SpecCode { code: "FOJS0007", family: "fo", gloss: "fn:xml-to-json: a string labeled escaped=\"true\", or a key labeled escaped-key=\"true\", contains an invalid JSON escape sequence (F&O 3.1 §17.5.4)." },
    SpecCode { code: "FOJS0008", family: "fo", gloss: "Cannot convert element to map: the selected layout is unsuitable for the element, or the plan makes it an error (F&O 4.0)." },
    SpecCode { code: "FOJS0009", family: "fo", gloss: "Cannot convert map to element (F&O 4.0)." },
    SpecCode { code: "FOJS0010", family: "fo", gloss: "Value not convertible to the type its conversion plan prescribes (F&O 4.0)." },
    SpecCode { code: "FONS0004", family: "fo", gloss: "No namespace binding found for prefix." },
    SpecCode { code: "FONS0005", family: "fo", gloss: "Base URI not defined in the static context." },
    SpecCode { code: "FOPA0001", family: "fo", gloss: "Raised by fn:path if the node supplied in the origin option is not an ancestor of the $node whose relative path is required." },
    SpecCode { code: "FOQM0001", family: "fo", gloss: "Raised by fn:load-xquery-module if the supplied module URI is zero-length." },
    SpecCode { code: "FOQM0002", family: "fo", gloss: "Raised by fn:load-xquery-module if no module can be found with the supplied module URI." },
    SpecCode { code: "FOQM0003", family: "fo", gloss: "Raised by fn:load-xquery-module if a static error (including a statically-detected type error) is encountered when processing the library module." },
    SpecCode { code: "FOQM0005", family: "fo", gloss: "Raised by fn:load-xquery-module if a value is supplied for the initial context item or for an external variable, and the value does not conform to the required type declared in the dynamically loaded module." },
    SpecCode { code: "FOQM0006", family: "fo", gloss: "Raised by fn:load-xquery-module if no XQuery processor is available supporting the requested XQuery version (or if none is available at all)." },
    SpecCode { code: "FORG0001", family: "fo", gloss: "Invalid value for cast or constructor." },
    SpecCode { code: "FORG0002", family: "fo", gloss: "Invalid argument to fn:resolve-uri." },
    SpecCode { code: "FORG0003", family: "fo", gloss: "fn:zero-or-one called with a sequence of more than one item." },
    SpecCode { code: "FORG0004", family: "fo", gloss: "fn:one-or-more called with an empty sequence." },
    SpecCode { code: "FORG0005", family: "fo", gloss: "fn:exactly-one called with a sequence of other than one item." },
    SpecCode { code: "FORG0006", family: "fo", gloss: "Effective boolean value undefined for this operand." },
    SpecCode { code: "FORG0008", family: "fo", gloss: "Raised by fn:dateTime if the two arguments both have timezones and the timezones are different." },
    SpecCode { code: "FORG0010", family: "fo", gloss: "Raised when the input to fn:parse-ietf-date does not match the prescribed grammar, or when it represents an invalid date/time such as 31 February." },
    SpecCode { code: "FORG0011", family: "fo", gloss: "Raised when the radix supplied to fn:parse-integer is not in the range 2 to 36." },
    SpecCode { code: "FORG0012", family: "fo", gloss: "Raised when the digits in the string supplied to fn:parse-integer are not in the range appropriate to the chosen radix." },
    SpecCode { code: "FORX0001", family: "fo", gloss: "Invalid regular-expression flags." },
    SpecCode { code: "FORX0002", family: "fo", gloss: "Invalid regular expression." },
    SpecCode { code: "FORX0003", family: "fo", gloss: "Regular expression matches the zero-length string." },
    SpecCode { code: "FORX0004", family: "fo", gloss: "Invalid replacement string." },
    SpecCode { code: "FOTY0012", family: "fo", gloss: "Raised by fn:data, or by implicit atomization, if applied to a node with no typed value, the main example being an element validated against a complex type that defines it to have element-only content." },
    SpecCode { code: "FOTY0013", family: "fo", gloss: "A map has no typed value; it cannot be atomized." },
    SpecCode { code: "FOTY0014", family: "fo", gloss: "A function item has no string value." },
    SpecCode { code: "FOTY0015", family: "fo", gloss: "A function item cannot be compared with fn:deep-equal." },
    SpecCode { code: "FOUP0001", family: "xu", gloss: "It is a dynamic error if the first operand of fn:put is not a node of a supported kind." },
    SpecCode { code: "FOUP0002", family: "xu", gloss: "It is a dynamic error if the second operand of fn:put is not a valid lexical representation of the xs:anyURI type." },
    SpecCode { code: "FOUP0003", family: "fo", gloss: "Selected node does not belong to the supplied value (fn:update, F&O 4.0)." },
    SpecCode { code: "FOUP0004", family: "fo", gloss: "Invalid replacement (fn:update, F&O 4.0)." },
    SpecCode { code: "FOUR0001", family: "fo", gloss: "A URI's authority has an open square bracket with no close square bracket (F&O 4.0)." },
    SpecCode { code: "FOUT1170", family: "fo", gloss: "Cannot read a resource for fn:unparsed-text." },
    SpecCode { code: "FOUT1190", family: "fo", gloss: "Cannot decode resource content." },
    SpecCode { code: "FOUT1200", family: "fo", gloss: "A dynamic error is raised if $encoding is absent and the processor cannot infer the encoding using external information and the encoding is not UTF-8." },
    SpecCode { code: "FOXT0001", family: "fo", gloss: "fn:transform: no suitable XSLT processor is available, or its API does not support a requested feature (F&O 3.1 §16.3.2)." },
    SpecCode { code: "FOXT0002", family: "fo", gloss: "fn:transform: an error in the supplied options, such as two mutually exclusive ones (F&O 3.1 §16.3.2)." },
    SpecCode { code: "FOXX0001", family: "fo", gloss: "Invalid options passed to a function." },
    SpecCode { code: "SENR0001", family: "se", gloss: "Sequence normalization: an attribute node, a namespace node or a function item in the sequence to serialize." },
    SpecCode { code: "SEPM0004", family: "se", gloss: "doctype-system, or standalone other than omit, with a result whose root has text-node children or more than one element child." },
    SpecCode { code: "SEPM0009", family: "se", gloss: "omit-xml-declaration=yes with standalone other than omit, or with a version other than 1.0 and a doctype-system." },
    SpecCode { code: "SEPM0010", family: "se", gloss: "The xml or xhtml output method with undeclare-prefixes=yes and version 1.0: prefix undeclaration is not possible in Namespaces in XML 1.0." },
    SpecCode { code: "SEPM0016", family: "se", gloss: "A serialization parameter value is invalid for its defined domain." },
    SpecCode { code: "SEPM0017", family: "se", gloss: "A serialization parameter document is not an output:serialization-parameters instance." },
    SpecCode { code: "SEPM0018", family: "se", gloss: "The use-character-maps setting extracted from a serialization-parameters instance maps a character to more than one string." },
    SpecCode { code: "SEPM0019", family: "se", gloss: "A serialization-parameters instance specifies the value of the same parameter more than once." },
    SpecCode { code: "SERE0006", family: "se", gloss: "The serialized result would not be well-formed under the requested XML version: a C0 control character under version 1.0." },
    SpecCode { code: "SERE0008", family: "se", gloss: "A character cannot be represented in the output encoding where a character reference is not allowed." },
    SpecCode { code: "SERE0012", family: "se", gloss: "normalization-form is fully-normalized and a relevant construct of the result begins with a composing character." },
    SpecCode { code: "SERE0014", family: "se", gloss: "The html output method below HTML5 with a control character HTML does not permit." },
    SpecCode { code: "SERE0015", family: "se", gloss: "The html output method with `>' inside a processing instruction." },
    SpecCode { code: "SERE0020", family: "se", gloss: "JSON output method: a numeric value (NaN, INF) cannot be represented as a JSON number." },
    SpecCode { code: "SERE0021", family: "se", gloss: "JSON output method: an item of a type the method does not serialize (a function item)." },
    SpecCode { code: "SERE0022", family: "se", gloss: "JSON output method: two keys of a map have the same string value and allow-duplicate-names is no." },
    SpecCode { code: "SERE0023", family: "se", gloss: "JSON output method: a sequence of more than one item cannot be one JSON value." },
    SpecCode { code: "SERE0024", family: "se", gloss: "Canonicalization failed: the output is not a well-formed XML document, or it binds a relative namespace URI (Serialization 4.0)." },
    SpecCode { code: "SERE0025", family: "se", gloss: "It is an error if the value being serialized using the CSV output method is not a supported CSV structure; in particular, if it is neither a map containing a rows entry nor a sequence of arrays, or if a member of a row array is not a single atomic item (Serialization 4.0)." },
    SpecCode { code: "SESU0007", family: "se", gloss: "The serializer does not support the requested encoding." },
    SpecCode { code: "SESU0011", family: "se", gloss: "The serializer does not support the requested normalization form." },
    SpecCode { code: "SESU0013", family: "se", gloss: "The serializer does not support the requested XML or HTML version." },
    SpecCode { code: "XPDY0000", family: "xp", gloss: "Dynamic error (unclassified)." },
    SpecCode { code: "XPDY0002", family: "xp", gloss: "Context item is absent." },
    SpecCode { code: "XPDY0050", family: "xp", gloss: "Operand of `treat as` does not match the type." },
    SpecCode { code: "XPDY0130", family: "xp", gloss: "Implementation-defined limit exceeded." },
    SpecCode { code: "XPST0003", family: "xp", gloss: "Expression is not a valid instance of the grammar." },
    SpecCode { code: "XPST0005", family: "xp", gloss: "Inferred static type is empty-sequence() for an expression other than () or data(())." },
    SpecCode { code: "XPST0008", family: "xp", gloss: "Reference to an undeclared name (variable or type)." },
    SpecCode { code: "XPST0017", family: "xp", gloss: "Function name and arity do not match any in-scope signature." },
    SpecCode { code: "XPST0021", family: "xp", gloss: "It is a static error if two fields in a record declaration have the same name." },
    SpecCode { code: "XPST0023", family: "xp", gloss: "It is a static error if a recursive record type cannot be instantiated (typically because it contains a self-reference that is neither optional nor emptiable). Processors are not required to detect this error." },
    SpecCode { code: "XPST0051", family: "xp", gloss: "Unknown atomic type name in a sequence type." },
    SpecCode { code: "XPST0080", family: "xp", gloss: "Cast/castable target must not be xs:NOTATION, xs:anySimpleType or xs:anyAtomicType." },
    SpecCode { code: "XPST0081", family: "xp", gloss: "Namespace prefix cannot be resolved." },
    SpecCode { code: "XPST0152", family: "xp", gloss: "It is a static error if a key type named in a TypedMapType is not a generalized atomic type." },
    SpecCode { code: "XPST0154", family: "xp", gloss: "It is a static error if a URIQualifiedName includes a prefix but no URI." },
    SpecCode { code: "XPTY0004", family: "xp", gloss: "Type error: value does not match the required type." },
    SpecCode { code: "XPTY0018", family: "xp", gloss: "The last step of a path yielded both nodes and non-nodes." },
    SpecCode { code: "XPTY0019", family: "xp", gloss: "Result of a non-final path step contains a non-node." },
    SpecCode { code: "XPTY0020", family: "xp", gloss: "Context item for an axis step is not a node." },
    SpecCode { code: "XPTY0117", family: "xp", gloss: "Function conversion: xs:untypedAtomic is not converted to xs:QName or xs:NOTATION (3.1.5.2)." },
    SpecCode { code: "XQDY0025", family: "xq", gloss: "It is a dynamic error if any attribute of a constructed element does not have a name that is distinct from the names of all other attributes of the constructed element." },
    SpecCode { code: "XQDY0026", family: "xq", gloss: "It is a dynamic error if the result of the content expression of a computed processing instruction constructor contains the string \"?>\"." },
    SpecCode { code: "XQDY0027", family: "xq", gloss: "In a validate expression, it is a dynamic error if the root element information item in the PSVI resulting from validation does not have the expected validity property: valid if validation mode is strict, or either valid or notKnown if validation mode is lax." },
    SpecCode { code: "XQDY0041", family: "xq", gloss: "It is a dynamic error if the value of the name expression in a computed processing instruction constructor cannot be cast to the type xs:NCName." },
    SpecCode { code: "XQDY0044", family: "xq", gloss: "It is a dynamic error the node-name of a node constructed by a computed attribute constructor has any of the following properties: Its namespace prefix is xmlns. It has no namespace prefix and its local name is xmlns. Its namespace URI is http://www.w3.org/2000/xmlns/. Its namespace prefix is xml and its namespace URI is not http://www.w3.org/XML/1998/namespace. Its namespace prefix is other than xml and its namespace URI is http://www.w3.org/XML/1998/namespace." },
    SpecCode { code: "XQDY0054", family: "xq", gloss: "It is a dynamic error if a cycle is encountered in the definition of a module's dynamic context components, for example because of a cycle in variable declarations." },
    SpecCode { code: "XQDY0061", family: "xq", gloss: "It is a dynamic error if the operand of a validate expression is a document node whose children do not consist of exactly one element node and zero or more comment and processing instruction nodes, in any order." },
    SpecCode { code: "XQDY0064", family: "xq", gloss: "It is a dynamic error if the value of the name expression in a computed processing instruction constructor is equal to \"XML\" (in any combination of upper and lower case)." },
    SpecCode { code: "XQDY0072", family: "xq", gloss: "It is a dynamic error if the result of the content expression of a computed comment constructor contains two adjacent hyphens or ends with a hyphen." },
    SpecCode { code: "XQDY0074", family: "xq", gloss: "It is a dynamic error if the value of the name expression in a computed element or attribute constructor cannot be converted to an expanded QName (for example, because it contains a namespace prefix not found in statically known namespaces.)" },
    SpecCode { code: "XQDY0084", family: "xq", gloss: "It is a dynamic error if the element validated by a validate statement does not have a top-level element declaration in the in-scope element declarations, if validation mode is strict." },
    SpecCode { code: "XQDY0096", family: "xq", gloss: "It is a dynamic error if the node-name of a node constructed by a computed element constructor has any of the following properties: Its namespace prefix is xmlns. Its namespace URI is http://www.w3.org/2000/xmlns/. Its namespace prefix is xml and its namespace URI is not http://www.w3.org/XML/1998/namespace. Its namespace prefix is other than xml and its namespace URI is http://www.w3.org/XML/1998/namespace." },
    SpecCode { code: "XQDY0101", family: "xq", gloss: "An error is raised if a computed namespace constructor attempts to do any of the following: Bind the prefix xml to some namespace URI other than http://www.w3.org/XML/1998/namespace. Bind a prefix other than xml to the namespace URI http://www.w3.org/XML/1998/namespace. Bind the prefix xmlns to any namespace URI. Bind a prefix to the namespace URI http://www.w3.org/2000/xmlns/. Bind any prefix (including the empty prefix) to a zero-length namespace URI." },
    SpecCode { code: "XQDY0102", family: "xq", gloss: "In an element constructor, if two or more namespace bindings in the in-scope bindings would have the same prefix, then an error is raised if they have different URIs; if they would have the same prefix and URI, duplicate bindings are ignored. If the name of an element in an element constructor is in no namespace, creating a default namespace for that element using a computed namespace constructor is an error." },
    SpecCode { code: "XQDY0137", family: "xq", gloss: "Duplicate key in a map constructor." },
    SpecCode { code: "XQST0012", family: "xq", gloss: "It is a static error if the set of definitions contained in all schemas imported by a Prolog do not satisfy the conditions for schema validity specified in Sections 3 and 5 of Part 1 of [XML Schema 1.0] or [XML Schema 1.1] --i.e., each definition must be valid, complete, and unique." },
    SpecCode { code: "XQST0022", family: "xq", gloss: "It is a static error if a namespace declaration attribute contains an EnclosedExpr." },
    SpecCode { code: "XQST0031", family: "xq", gloss: "It is a static error if the version number specified in a version declaration is not supported by the implementation." },
    SpecCode { code: "XQST0032", family: "xq", gloss: "A static error is raised if a Prolog contains more than one base URI declaration." },
    SpecCode { code: "XQST0033", family: "xq", gloss: "It is a static error if a module contains multiple bindings for the same namespace prefix." },
    SpecCode { code: "XQST0034", family: "xq", gloss: "It is a static error if multiple functions declared or imported by a module have the same number of arguments and their expanded QNames are equal (as defined by the eq operator)." },
    SpecCode { code: "XQST0038", family: "xq", gloss: "It is a static error if a Prolog contains more than one default collation declaration, or the value specified by a default collation declaration is not present in statically known collations." },
    SpecCode { code: "XQST0039", family: "xq", gloss: "It is a static error for a function declaration or an inline function expression to have more than one parameter with the same name." },
    SpecCode { code: "XQST0040", family: "xq", gloss: "It is a static error if the attributes specified by a direct element constructor do not have distinct expanded QNames." },
    SpecCode { code: "XQST0045", family: "xq", gloss: "It is a static error if the name of a variable annotation, a function annotation, or the function name in a function declaration is in a reserved namespace." },
    SpecCode { code: "XQST0047", family: "xq", gloss: "It is a static error if multiple module imports in the same Prolog specify the same target namespace." },
    SpecCode { code: "XQST0048", family: "xq", gloss: "It is a static error if a function or variable declared in a library module is not in the target namespace of the library module." },
    SpecCode { code: "XQST0049", family: "xq", gloss: "It is a static error if two or more variables declared or imported by a module have equal expanded QNames (as defined by the eq operator.)" },
    SpecCode { code: "XQST0052", family: "xq", gloss: "The type named in a cast or castable expression must be the name of a type defined in the in-scope schema types, and the type must be simple." },
    SpecCode { code: "XQST0055", family: "xq", gloss: "It is a static error if a Prolog contains more than one copy-namespaces declaration." },
    SpecCode { code: "XQST0057", family: "xq", gloss: "It is a static error if a schema import binds a namespace prefix but does not specify a target namespace other than a zero-length string." },
    SpecCode { code: "XQST0058", family: "xq", gloss: "It is a static error if multiple schema imports specify the same target namespace." },
    SpecCode { code: "XQST0059", family: "xq", gloss: "It is a static error if an implementation is unable to process a schema or module import by finding a schema or module with the specified target namespace." },
    SpecCode { code: "XQST0060", family: "xq", gloss: "It is a static error if the name of a function in a function declaration is not in a namespace (expanded QName has a null namespace URI)." },
    SpecCode { code: "XQST0065", family: "xq", gloss: "A static error is raised if a Prolog contains more than one ordering mode declaration." },
    SpecCode { code: "XQST0066", family: "xq", gloss: "More than one default element/type namespace declaration, or more than one default function namespace declaration, in a prolog." },
    SpecCode { code: "XQST0067", family: "xq", gloss: "A static error is raised if a Prolog contains more than one construction declaration." },
    SpecCode { code: "XQST0068", family: "xq", gloss: "A static error is raised if a Prolog contains more than one boundary-space declaration." },
    SpecCode { code: "XQST0069", family: "xq", gloss: "More than one empty order declaration in a prolog." },
    SpecCode { code: "XQST0070", family: "xq", gloss: "A static error is raised if one of the predefined prefixes xml or xmlns appears in a namespace declaration or a default namespace declaration, or if any of the following conditions is statically detected in any expression or declaration: The prefix xml is bound to some namespace URI other than http://www.w3.org/XML/1998/namespace. A prefix other than xml is bound to the namespace URI http://www.w3.org/XML/1998/namespace. The prefix xmlns is bound to any namespace URI. A prefix other than xmlns is bound to the namespace URI http://www.w3.org/2000/xmlns/." },
    SpecCode { code: "XQST0071", family: "xq", gloss: "A static error is raised if the namespace declaration attributes of a direct element constructor do not have distinct names." },
    SpecCode { code: "XQST0076", family: "xq", gloss: "It is a static error if a collation subclause in an order by clause of a FLWOR expression does not identify a collation that is present in statically known collations." },
    SpecCode { code: "XQST0079", family: "xq", gloss: "It is a static error if an extension expression contains neither a pragma that is recognized by the implementation nor an expression enclosed in curly braces." },
    SpecCode { code: "XQST0085", family: "xq", gloss: "It is a static error if the namespace URI in a namespace declaration attribute is a zero-length string, and the implementation does not support [XML Names 1.1]." },
    SpecCode { code: "XQST0087", family: "xq", gloss: "It is a static error if the encoding specified in a Version Declaration does not conform to the definition of EncName specified in [XML 1.0]." },
    SpecCode { code: "XQST0088", family: "xq", gloss: "It is a static error if the literal that specifies the target namespace in a module import or a module declaration is of zero length." },
    SpecCode { code: "XQST0089", family: "xq", gloss: "It is a static error if a variable bound in a for or window clause of a FLWOR expression, and its associated positional variable, do not have distinct names (expanded QNames)." },
    SpecCode { code: "XQST0090", family: "xq", gloss: "It is a static error if a character reference does not identify a valid character in the version of XML that is in use." },
    SpecCode { code: "XQST0094", family: "xq", gloss: "The name of each grouping variable must be equal (by the eq operator on expanded QNames) to the name of a variable in the input tuple stream." },
    SpecCode { code: "XQST0097", family: "xq", gloss: "It is a static error for a decimal-format to specify a value that is not valid for a given property, as described in statically known decimal formats" },
    SpecCode { code: "XQST0098", family: "xq", gloss: "It is a static error if, for any named or unnamed decimal format, the properties representing characters used in a picture string do not each have distinct values. The following properties represent characters used in a picture string: decimal-separator, exponent-separator, grouping-separator, percent, per-mille, the family of ten decimal digits starting with zero-digit, digit, and pattern-separator." },
    SpecCode { code: "XQST0099", family: "xq", gloss: "No module may contain more than one ContextItemDecl." },
    SpecCode { code: "XQST0103", family: "xq", gloss: "All variables in a window clause must have distinct names." },
    SpecCode { code: "XQST0104", family: "xq", gloss: "A TypeName that is specified in a validate expression must be found in the in-scope schema definitions" },
    SpecCode { code: "XQST0106", family: "xq", gloss: "It is a static error if a function declaration contains both a %private and a %public annotation." },
    SpecCode { code: "XQST0108", family: "xq", gloss: "It is a static error if an output declaration occurs in a library module." },
    SpecCode { code: "XQST0109", family: "xq", gloss: "It is a static error if the local name of an output declaration in the http://www.w3.org/2010/xslt-xquery-serialization namespace is not one of the serialization parameter names listed in C.1 Static Context Components, or if the name of an output declaration is use-character-maps ." },
    SpecCode { code: "XQST0110", family: "xq", gloss: "It is a static error if the same serialization parameter is used more than once in an output declaration." },
    SpecCode { code: "XQST0111", family: "xq", gloss: "It is a static error for a query prolog to contain two decimal formats with the same name, or to contain two default decimal formats." },
    SpecCode { code: "XQST0113", family: "xq", gloss: "Specifying a VarValue or VarDefaultValue for a context item declaration in a library module is a static error." },
    SpecCode { code: "XQST0114", family: "xq", gloss: "It is a static error for a decimal format declaration to define the same property more than once." },
    SpecCode { code: "XQST0115", family: "xq", gloss: "It is a static error if the document specified by the option \"http://www.w3.org/2010/xslt-xquery-serialization\":parameter-document raises a serialization error." },
    SpecCode { code: "XQST0116", family: "xq", gloss: "It is a static error if a variable declaration contains both a %private and a %public annotation, more than one %private annotation, or more than one %public annotation." },
    SpecCode { code: "XQST0118", family: "xq", gloss: "In a direct element constructor, the name used in the end tag must exactly match the name used in the corresponding start tag, including its prefix or absence of a prefix." },
    SpecCode { code: "XQST0119", family: "xq", gloss: "It is a static error if the implementation is not able to process the value of an output:parameter-document declaration to produce an XDM instance." },
    SpecCode { code: "XQST0125", family: "xq", gloss: "It is a static error if an inline function expression is annotated as %public or %private." },
    SpecCode { code: "XQST0134", family: "xq", gloss: "The namespace axis is not supported." },
    SpecCode { code: "XQST0140", family: "xq", gloss: "It is a static error if a named item type declaration is recursive, unless it satisfies the conditions defined in 3.2.8.3.1 Recursive Record Types." },
    SpecCode { code: "XQST0146", family: "xq", gloss: "It is a static error if two or more item types declared or imported by a module have equal expanded QNames (as defined by the eq operator.)" },
    SpecCode { code: "XQST0148", family: "xq", gloss: "It is a static error if an optional parameter in a function declaration is followed by a parameter that does not have a default value." },
    SpecCode { code: "XQST0155", family: "xq", gloss: "It is a static error if the name following extends in a labeled record declaration does not identify a labeled record type, if a labeled record type extends itself, directly or indirectly, or if the declared type of a redeclared fixed field is not a subtype of the declared type of the inherited field." },
    SpecCode { code: "XQTY0024", family: "xq", gloss: "It is a type error if the content sequence in an element constructor contains an attribute node following a node that is not an attribute node." },
    SpecCode { code: "XQTY0030", family: "xq", gloss: "It is a type error if the argument of a validate expression does not evaluate to exactly one document or element node." },
    SpecCode { code: "XQTY0086", family: "xq", gloss: "It is a type error if the typed value of a copied element or attribute node is namespace-sensitive when construction mode is preserve and copy-namespaces mode is no-preserve." },
    SpecCode { code: "XQTY0105", family: "xq", gloss: "It is a type error if the content sequence in an element constructor contains a function." },
    SpecCode { code: "XQTY0153", family: "xq", gloss: "The expression of a finally clause must return an empty sequence (XQuery 4.0)." },
    SpecCode { code: "XTDE0000", family: "xt", gloss: "Dynamic error (unclassified)." },
    SpecCode { code: "XTDE0030", family: "xt", gloss: "The effective value of an attribute value template is not one of the permitted values for that attribute." },
    SpecCode { code: "XTDE0040", family: "xt", gloss: "The stylesheet invocation's initial-template name does not match any named template, or names one that is not public or final." },
    SpecCode { code: "XTDE0041", family: "xt", gloss: "The initial function is not a public function with that arity." },
    SpecCode { code: "XTDE0044", family: "xt", gloss: "The invocation names an initial mode but supplies no initial match selection." },
    SpecCode { code: "XTDE0045", family: "xt", gloss: "The stylesheet invocation's initial mode is not eligible as an initial mode (not public or final)." },
    SpecCode { code: "XTDE0050", family: "xt", gloss: "A visible stylesheet parameter that is explicitly or implicitly mandatory has no value supplied when the stylesheet is primed; for a static parameter, prior to the static analysis phase." },
    SpecCode { code: "XTDE0410", family: "xt", gloss: "Sequence constructor produced a node where one is not allowed." },
    SpecCode { code: "XTDE0420", family: "xt", gloss: "Attribute or namespace node created after a child." },
    SpecCode { code: "XTDE0430", family: "xt", gloss: "A namespace node conflicts with one already on the element." },
    SpecCode { code: "XTDE0440", family: "xt", gloss: "A namespace node with no name (a default namespace) on an element in no namespace." },
    SpecCode { code: "XTDE0450", family: "xt", gloss: "A map (or other non-node item) cannot be added to the content of a node." },
    SpecCode { code: "XTDE0540", family: "xt", gloss: "xsl:mode on-multiple-match=\"fail\" and more than one template rule of equal import precedence and priority matched." },
    SpecCode { code: "XTDE0555", family: "xt", gloss: "xsl:mode on-no-match=\"fail\" and no template matched." },
    SpecCode { code: "XTDE0560", family: "xt", gloss: "xsl:next-match used where there is no current template rule." },
    SpecCode { code: "XTDE0565", family: "xt", gloss: "fn:apply-templates selects a mode that is not explicitly declared in the containing package, or accepted from a used package, or whose visibility is private (XSLT 4.0)." },
    SpecCode { code: "XTDE0640", family: "xt", gloss: "A global variable, key or function definition is circular." },
    SpecCode { code: "XTDE0700", family: "xt", gloss: "A required parameter was not supplied." },
    SpecCode { code: "XTDE0820", family: "xt", gloss: "A computed element name is not a lexical QName." },
    SpecCode { code: "XTDE0830", family: "xt", gloss: "A computed element name uses a prefix that is not bound." },
    SpecCode { code: "XTDE0835", family: "xt", gloss: "xsl:element's namespace attribute is not an xs:anyURI, or is the xmlns namespace URI." },
    SpecCode { code: "XTDE0850", family: "xt", gloss: "A computed attribute name is not a lexical QName." },
    SpecCode { code: "XTDE0855", family: "xt", gloss: "xsl:attribute with no namespace attribute: the effective value of the name attribute is the string xmlns." },
    SpecCode { code: "XTDE0860", family: "xt", gloss: "A computed attribute name uses a prefix that is not bound." },
    SpecCode { code: "XTDE0865", family: "xt", gloss: "xsl:attribute's namespace attribute is not an xs:anyURI, or is the xmlns namespace URI." },
    SpecCode { code: "XTDE0890", family: "xt", gloss: "xsl:processing-instruction: the name is not both an NCName and a PITarget (not `xml' in any case)." },
    SpecCode { code: "XTDE0905", family: "xt", gloss: "xsl:namespace: the string value is the reserved xmlns namespace URI (the anyURI-lexical half of the rule is vacuous under XSD 1.1)." },
    SpecCode { code: "XTDE0920", family: "xt", gloss: "xsl:namespace: the name is neither a zero-length string nor an NCName, or is \"xmlns\"." },
    SpecCode { code: "XTDE0925", family: "xt", gloss: "xsl:namespace: the \"xml\" prefix and the XML namespace URI must be bound to each other, not to anything else." },
    SpecCode { code: "XTDE0930", family: "xt", gloss: "xsl:namespace: the URI evaluates to a zero-length string." },
    SpecCode { code: "XTDE0980", family: "xt", gloss: "xsl:number: an item in the value attribute's atomized result cannot convert to a non-negative integer." },
    SpecCode { code: "XTDE1030", family: "xt", gloss: "A pair of sort key values cannot be ordered: the XPath lt operator raises an error for them (XSLT 3.0 §13.1.2)." },
    SpecCode { code: "XTDE1035", family: "xt", gloss: "The collation attribute of xsl:sort is not a URI the processor recognises as referring to a collation." },
    SpecCode { code: "XTDE1061", family: "xt", gloss: "The current-group function is used when the current group is absent, or in the course of evaluating a pattern." },
    SpecCode { code: "XTDE1071", family: "xt", gloss: "The current-grouping-key function is used when the current grouping key is absent, or in the course of evaluating a pattern." },
    SpecCode { code: "XTDE1110", family: "xt", gloss: "It is a dynamic error if the collation URI specified to xsl:for-each-group (after resolving against the base URI) is a collation that is not recognized by the implementation." },
    SpecCode { code: "XTDE1140", family: "xt", gloss: "The effective value of xsl:analyze-string/@regex does not conform to the regular-expression syntax." },
    SpecCode { code: "XTDE1145", family: "xt", gloss: "The effective value of xsl:analyze-string/@flags is invalid." },
    SpecCode { code: "XTDE1160", family: "xt", gloss: "fn:document: a fragment identifier the processor does not recognise for the media type, or one selecting something other than nodes." },
    SpecCode { code: "XTDE1162", family: "xt", gloss: "When a URI reference is a relative reference, it is a dynamic error if no base URI is available to resolve the relative reference." },
    SpecCode { code: "XTDE1260", family: "xt", gloss: "No xsl:key declaration with the requested name is in scope." },
    SpecCode { code: "XTDE1262", family: "xt", gloss: "fn:map-for-key names a key that uses a collation other than the Unicode Codepoint Collation, or is defined with composite=yes (spec:xslt-40#func-map-for-key “fn:map-for-key”)." },
    SpecCode { code: "XTDE1270", family: "xt", gloss: "fn:key with no context node, or over a tree whose root is not a document node." },
    SpecCode { code: "XTDE1280", family: "xt", gloss: "No decimal-format with the requested name is in scope." },
    SpecCode { code: "XTDE1310", family: "xt", gloss: "A format-number picture string does not conform to F&O's sub-picture rules, evaluated within an XSLT stylesheet." },
    SpecCode { code: "XTDE1360", family: "xt", gloss: "fn:current is evaluated when the context item is absent (as in a stylesheet function's body)." },
    SpecCode { code: "XTDE1370", family: "xt", gloss: "fn:unparsed-entity-uri: $node, or the context item when it is omitted, is in a tree whose root is not a document node." },
    SpecCode { code: "XTDE1380", family: "xt", gloss: "fn:unparsed-entity-public-id: $node, or the context item when it is omitted, is in a tree whose root is not a document node." },
    SpecCode { code: "XTDE1390", family: "xt", gloss: "fn:system-property argument is not a QName, or its prefix is not in scope." },
    SpecCode { code: "XTDE1400", family: "xt", gloss: "fn:function-available argument is not a QName, or its prefix is not in scope." },
    SpecCode { code: "XTDE1425", family: "xt", gloss: "It is a dynamic error to evaluate an extension function call under XSLT 1.0 backwards-compatible behavior when no implementation of the extension function is available." },
    SpecCode { code: "XTDE1428", family: "xt", gloss: "fn:type-available argument is not a QName, or its prefix is not in scope." },
    SpecCode { code: "XTDE1440", family: "xt", gloss: "fn:element-available argument is not a QName, or its prefix is not in scope." },
    SpecCode { code: "XTDE1450", family: "xslt", gloss: "An extension instruction is not available and has no xsl:fallback." },
    SpecCode { code: "XTDE1460", family: "xt", gloss: "The format attribute of xsl:result-document is not a valid EQName, or names no output definition in the containing package." },
    SpecCode { code: "XTDE1480", family: "xt", gloss: "xsl:result-document evaluated in temporary output state." },
    SpecCode { code: "XTDE1490", family: "xt", gloss: "Two result documents written to the same URI." },
    SpecCode { code: "XTDE1500", family: "xt", gloss: "A resource both read and written in one transformation, by the same absolute URI." },
    SpecCode { code: "XTDE2210", family: "xt", gloss: "Corresponding xsl:merge-key elements of two merge sources differ in the effective value, or the presence, of lang, order, collation, case-order or data-type." },
    SpecCode { code: "XTDE2220", family: "xt", gloss: "An input sequence to xsl:merge is not sorted by its merge keys and sort-before-merge is not yes." },
    SpecCode { code: "XTDE3052", family: "xt", gloss: "An invocation of an abstract component was evaluated; no package supplied an implementation." },
    SpecCode { code: "XTDE3086", family: "xt", gloss: "xsl:global-context-item specifies use=\"required\" and no global context item was supplied." },
    SpecCode { code: "XTDE3160", family: "xt", gloss: "xsl:evaluate: the dynamic XPath expression fails to parse or has a static error." },
    SpecCode { code: "XTDE3175", family: "xt", gloss: "xsl:evaluate is disabled in this configuration." },
    SpecCode { code: "XTDE3340", family: "xt", gloss: "fn:accumulator-before/after names an undeclared accumulator." },
    SpecCode { code: "XTDE3350", family: "xt", gloss: "The accumulator has no value at this node (or is not applicable)." },
    SpecCode { code: "XTDE3362", family: "xt", gloss: "fn:accumulator-before/after called on a node of a tree to which the accumulator is not applicable — the initial match selection's tree under an initial mode whose xsl:mode does not name it in use-accumulators." },
    SpecCode { code: "XTDE3365", family: "xt", gloss: "xsl:map: two entries with the same key." },
    SpecCode { code: "XTDE3400", family: "xt", gloss: "An accumulator's value depends on itself." },
    SpecCode { code: "XTDE3480", family: "xt", gloss: "The current-merge-group function is used when the current merge group is absent." },
    SpecCode { code: "XTDE3490", family: "xt", gloss: "The $source argument of current-merge-group matches the name of no xsl:merge-source of the current merge operation." },
    SpecCode { code: "XTDE3510", family: "xt", gloss: "The current-merge-key function is used when the current merge key is absent." },
    SpecCode { code: "XTDE3530", family: "xt", gloss: "xsl:try cannot recover the state of a final result tree because rollback-output=\"no\" disabled recovery." },
    SpecCode { code: "XTMM9000", family: "xt", gloss: "xsl:message terminate=\"yes\" was reached." },
    SpecCode { code: "XTMM9001", family: "xt", gloss: "xsl:assert: the test attribute evaluates to false." },
    SpecCode { code: "XTSE0010", family: "xt", gloss: "An element or attribute is not permitted where it appears." },
    SpecCode { code: "XTSE0020", family: "xt", gloss: "An attribute value is outside its declared lexical space." },
    SpecCode { code: "XTSE0080", family: "xt", gloss: "A stylesheet declares a construct in a reserved namespace (xsl, fn, xs, xsi, math, map, array, err, xml)." },
    SpecCode { code: "XTSE0085", family: "xt", gloss: "Static error to use a reserved namespace in the name of any extension function or extension instruction, other than a function or instruction defined in this specification or in a normatively referenced specification. It is a static error to use a prefix bound to a reserved namespace in the [xsl:]extension-element-prefixes attribute." },
    SpecCode { code: "XTSE0090", family: "xt", gloss: "An attribute is not permitted on this element." },
    SpecCode { code: "XTSE0110", family: "xt", gloss: "The version attribute of a stylesheet module's root is not a valid xs:decimal." },
    SpecCode { code: "XTSE0120", family: "xt", gloss: "An xsl:stylesheet, xsl:transform, or xsl:package element must not have any text node children. (This rule applies after stripping of whitespace text nodes as described in 4.3 Stripping Whitespace from the Stylesheet.)" },
    SpecCode { code: "XTSE0122", family: "xt", gloss: "A token of the fixed-namespaces attribute has no permitted form, locates no namespace well-formed XML document as a URI, or binds xmlns, or binds xml and the XML namespace other than to each other (XSLT 4.0)." },
    SpecCode { code: "XTSE0125", family: "xt", gloss: "It is a static error if the value of an [xsl:]default-collation attribute, after resolving against the base URI, contains no URI that the implementation recognizes as a collation URI." },
    SpecCode { code: "XTSE0130", family: "xt", gloss: "An xsl:stylesheet, xsl:transform or xsl:package element has a child element whose name has a null namespace URI." },
    SpecCode { code: "XTSE0150", family: "xt", gloss: "Stylesheet root element is not xsl:stylesheet or xsl:transform." },
    SpecCode { code: "XTSE0165", family: "xt", gloss: "Cannot retrieve the included or imported stylesheet module." },
    SpecCode { code: "XTSE0170", family: "xt", gloss: "An xsl:include element is not a top-level element." },
    SpecCode { code: "XTSE0180", family: "xt", gloss: "A stylesheet module directly or indirectly includes itself." },
    SpecCode { code: "XTSE0190", family: "xt", gloss: "An xsl:import element is not a top-level element." },
    SpecCode { code: "XTSE0210", family: "xt", gloss: "A stylesheet module directly or indirectly imports itself." },
    SpecCode { code: "XTSE0215", family: "xt", gloss: "xsl:import-schema contains an xs:schema element and has a schema-location attribute, or a namespace attribute conflicting with the contained schema's target namespace." },
    SpecCode { code: "XTSE0220", family: "xt", gloss: "An imported schema document cannot be retrieved or is not a valid schema." },
    SpecCode { code: "XTSE0260", family: "xt", gloss: "An XSLT element that is required to be empty has content other than comments or processing instructions." },
    SpecCode { code: "XTSE0265", family: "xt", gloss: "One stylesheet module in a package specifies input-type-annotations=\"strip\" and another specifies \"preserve\" (XSLT 3.0 §4.4.1)." },
    SpecCode { code: "XTSE0270", family: "xt", gloss: "The same NameTest appears in both an xsl:strip-space and an xsl:preserve-space declaration of the same import precedence." },
    SpecCode { code: "XTSE0280", family: "xt", gloss: "A prefixed lexical QName used as an attribute value (or within an XPath expression) in the stylesheet has a prefix with no in-scope namespace declaration." },
    SpecCode { code: "XTSE0340", family: "xt", gloss: "An XSLT pattern is not in the pattern grammar." },
    SpecCode { code: "XTSE0350", family: "xt", gloss: "Unescaped left curly bracket in a fixed part of an attribute value template." },
    SpecCode { code: "XTSE0370", family: "xt", gloss: "Unescaped right curly bracket in a fixed part of an attribute value template." },
    SpecCode { code: "XTSE0500", family: "xt", gloss: "An xsl:template has neither match nor name; or mode/priority without match; or visibility without name." },
    SpecCode { code: "XTSE0530", family: "xt", gloss: "xsl:template/@priority is not a valid xs:decimal." },
    SpecCode { code: "XTSE0545", family: "xt", gloss: "Two xsl:mode declarations of one mode at the same import precedence give conflicting explicit values for an attribute." },
    SpecCode { code: "XTSE0550", family: "xt", gloss: "xsl:template/@mode: empty list, repeated token, invalid token, or #all with others." },
    SpecCode { code: "XTSE0580", family: "xt", gloss: "Two sibling xsl:param elements have name attributes representing the same expanded QName." },
    SpecCode { code: "XTSE0620", family: "xt", gloss: "A variable-binding element (xsl:variable, xsl:param, xsl:with-param) has both select and non-empty content." },
    SpecCode { code: "XTSE0630", family: "xt", gloss: "A package contains more than one non-hidden binding of a global variable with the same name and the same import precedence, and none with that name at a higher precedence." },
    SpecCode { code: "XTSE0650", family: "xt", gloss: "xsl:call-template/@name does not match any named template." },
    SpecCode { code: "XTSE0660", family: "xt", gloss: "A package contains more than one template with the same name and the same import precedence, and none with that name at a higher precedence." },
    SpecCode { code: "XTSE0670", family: "xt", gloss: "Two sibling xsl:with-param elements have name attributes representing the same expanded QName." },
    SpecCode { code: "XTSE0680", family: "xt", gloss: "xsl:call-template passes a non-tunnel parameter the called template does not declare as a non-tunnel parameter (not under XSLT 1.0 behavior)." },
    SpecCode { code: "XTSE0690", family: "xt", gloss: "xsl:call-template does not supply a value for a required non-tunnel parameter." },
    SpecCode { code: "XTSE0710", family: "xt", gloss: "A use-attribute-sets reference names an undefined xsl:attribute-set." },
    SpecCode { code: "XTSE0720", family: "xt", gloss: "An attribute set is dependent on itself." },
    SpecCode { code: "XTSE0730", family: "xt", gloss: "An xsl:attribute-set with streamable=\"yes\" references, in use-attribute-sets, a set that does not specify streamable=\"yes\"." },
    SpecCode { code: "XTSE0740", family: "xt", gloss: "A stylesheet function's name is not in a namespace." },
    SpecCode { code: "XTSE0760", family: "xt", gloss: "An xsl:param of an xsl:function has a select attribute or content; a function's parameters take their values from the call." },
    SpecCode { code: "XTSE0761", family: "xt", gloss: "An xsl:param child of an xsl:function specifies required=\"no\" while a following-sibling xsl:param does not (XSLT 4.0: optional parameters come last)." },
    SpecCode { code: "XTSE0770", family: "xt", gloss: "Two xsl:function declarations have the same name and arity at the same import precedence, with no declaration of higher precedence." },
    SpecCode { code: "XTSE0805", family: "xt", gloss: "Static error if an attribute on a literal result element is in the XSLT namespace, unless it is one of the attributes explicitly defined in this specification." },
    SpecCode { code: "XTSE0808", family: "xt", gloss: "Static error if a namespace prefix is used within the [xsl:]exclude-result-prefixes attribute and there is no namespace binding in scope for that prefix." },
    SpecCode { code: "XTSE0809", family: "xt", gloss: "Static error if the value #default is used within the [xsl:]exclude-result-prefixes attribute and the parent element of the [xsl:]exclude-result-prefixes attribute has no default namespace." },
    SpecCode { code: "XTSE0810", family: "xt", gloss: "Two xsl:namespace-alias declarations share a literal namespace URI and import precedence but disagree on the target." },
    SpecCode { code: "XTSE0812", family: "xt", gloss: "xsl:namespace-alias prefix has no in-scope declaration." },
    SpecCode { code: "XTSE0840", family: "xt", gloss: "Static error if the select attribute of the xsl:attribute element is present unless the element has empty content." },
    SpecCode { code: "XTSE0870", family: "xt", gloss: "Static error if the select attribute of the xsl:value-of element is present when the content of the element is non-empty." },
    SpecCode { code: "XTSE0880", family: "xt", gloss: "Static error if the select attribute of the xsl:processing-instruction element is present unless the element has empty content." },
    SpecCode { code: "XTSE0910", family: "xt", gloss: "xsl:namespace has select together with non-fallback content, or neither select nor content." },
    SpecCode { code: "XTSE0940", family: "xt", gloss: "Static error if the select attribute of the xsl:comment element is present unless the element has empty content." },
    SpecCode { code: "XTSE0975", family: "xt", gloss: "Static error if the value attribute of xsl:number is present unless the select, level, count, and from attributes are all absent." },
    SpecCode { code: "XTSE1015", family: "xt", gloss: "An xsl:sort element with a select attribute has non-empty content." },
    SpecCode { code: "XTSE1017", family: "xt", gloss: "Static error if an xsl:sort element other than the first in a sequence of sibling xsl:sort elements has a stable attribute." },
    SpecCode { code: "XTSE1040", family: "xt", gloss: "An xsl:perform-sort instruction with a select attribute has content other than xsl:sort and xsl:fallback." },
    SpecCode { code: "XTSE1060", family: "xt", gloss: "Static error if the current-group function is used within a pattern." },
    SpecCode { code: "XTSE1070", family: "xt", gloss: "Static error if the current-grouping-key function is used within a pattern." },
    SpecCode { code: "XTSE1080", family: "xt", gloss: "xsl:for-each-group needs exactly one grouping attribute." },
    SpecCode { code: "XTSE1090", family: "xt", gloss: "It is a static error to specify the collation attribute or the composite attribute if neither the group-by attribute nor group-adjacent attribute is specified." },
    SpecCode { code: "XTSE1130", family: "xt", gloss: "Static error if the xsl:analyze-string instruction contains neither an xsl:matching-substring nor an xsl:non-matching-substring element." },
    SpecCode { code: "XTSE1205", family: "xt", gloss: "xsl:key requires exactly one of `use` or non-empty content." },
    SpecCode { code: "XTSE1210", family: "xt", gloss: "It is a static error if the xsl:key declaration has a collation attribute whose value (after resolving against the base URI) is not a URI recognized by the implementation as referring to a collation." },
    SpecCode { code: "XTSE1220", family: "xt", gloss: "It is a static error if there are several xsl:key declarations in the same package with the same key name and different effective collations." },
    SpecCode { code: "XTSE1222", family: "xt", gloss: "Static error if there are several xsl:key declarations in a package with the same key name and different effective values for the composite attribute." },
    SpecCode { code: "XTSE1290", family: "xt", gloss: "Static error if a named or unnamed decimal format contains two conflicting values for the same attribute in different xsl:decimal-format declarations having the same import precedence, unless there is another definition of the same attribute with higher import precedence." },
    SpecCode { code: "XTSE1295", family: "xt", gloss: "Static error if the character specified in the zero-digit attribute is not a digit or is a digit that does not have the numeric value zero." },
    SpecCode { code: "XTSE1300", family: "xt", gloss: "Static error if, for any named or unnamed decimal format, the variables representing characters used in a picture string do not each have distinct values. These variables are decimal-separator-sign, grouping-sign, percent-sign, per-mille-sign, digit-zero-sign, digit-sign, and pattern-separator-sign." },
    SpecCode { code: "XTSE1430", family: "xt", gloss: "Static error if there is no namespace bound to the prefix on the element bearing the [xsl:]extension-element-prefixes attribute or, when #default is specified, if there is no default namespace." },
    SpecCode { code: "XTSE1505", family: "xt", gloss: "An instruction (xsl:source-document, xsl:element, xsl:attribute, xsl:copy, xsl:copy-of, or a literal result element) has both a `type` and a `validation` attribute." },
    SpecCode { code: "XTSE1520", family: "xt", gloss: "The type attribute of xsl:element/attribute/copy/copy-of/document (or xsl:type on a literal result element) is not a valid, resolvable type name." },
    SpecCode { code: "XTSE1530", family: "xt", gloss: "xsl:attribute's type attribute refers to a complex type definition." },
    SpecCode { code: "XTSE1560", family: "xt", gloss: "Static error if two xsl:output declarations within an output definition specify explicit values for the same attribute (other than cdata-section-elements, suppress-indentation, and use-character-maps), with the values of the attributes being not equal, unless there is another xsl:output declaration within the same output definition that has higher import precedence and that specifies an explicit value for the same attribute." },
    SpecCode { code: "XTSE1570", family: "xt", gloss: "xsl:output's method is no valid EQName, or an unprefixed one names no Serialization 3.1 method." },
    SpecCode { code: "XTSE1580", family: "xt", gloss: "Two or more xsl:character-map declarations with the same name and the same import precedence, and none higher." },
    SpecCode { code: "XTSE1590", family: "xt", gloss: "A use-character-maps name on xsl:output or xsl:character-map matches no xsl:character-map in the containing package." },
    SpecCode { code: "XTSE1600", family: "xt", gloss: "An xsl:character-map references itself, directly or indirectly, through use-character-maps." },
    SpecCode { code: "XTSE1650", family: "xt", gloss: "xsl:import-schema in a processor that is not schema-aware." },
    SpecCode { code: "XTSE1660", family: "xt", gloss: "xsl:element requires a name attribute." },
    SpecCode { code: "XTSE2200", family: "xt", gloss: "Two xsl:merge-source children of one xsl:merge have different numbers of xsl:merge-key children." },
    SpecCode { code: "XTSE3000", family: "xt", gloss: "xsl:use-package names a package that is not available at the requested version." },
    SpecCode { code: "XTSE3008", family: "xt", gloss: "An xsl:use-package appears in a stylesheet module not at the stylesheet level of the package's principal module." },
    SpecCode { code: "XTSE3010", family: "xt", gloss: "A component's explicit exposed visibility (xsl:expose naming it) is inconsistent with its declared visibility." },
    SpecCode { code: "XTSE3020", family: "xt", gloss: "A non-wildcard token in xsl:expose/@names matches no component in the containing package." },
    SpecCode { code: "XTSE3022", family: "xt", gloss: "xsl:expose with component=\"*\" has a `names` attribute that is not a wildcard." },
    SpecCode { code: "XTSE3025", family: "xt", gloss: "An xsl:expose declaration would make a component abstract when it is not declared abstract." },
    SpecCode { code: "XTSE3030", family: "xt", gloss: "A non-wildcard token in xsl:accept/@names matches no component in the used package." },
    SpecCode { code: "XTSE3032", family: "xt", gloss: "The component attribute of xsl:accept specifies * (all component kinds) and the names attribute is not a wildcard." },
    SpecCode { code: "XTSE3040", family: "xt", gloss: "The visibility an xsl:accept assigns is incompatible with the component's visibility in the used package." },
    SpecCode { code: "XTSE3050", family: "xt", gloss: "Two or more homonymous components are accepted into one package with a visibility other than hidden." },
    SpecCode { code: "XTSE3051", family: "xt", gloss: "A non-wildcard token in xsl:accept/@names matches a component declared in an xsl:override child of the same xsl:use-package." },
    SpecCode { code: "XTSE3055", family: "xt", gloss: "A component declaration in xsl:override is homonymous with another declaration of the using package, regardless of import precedence." },
    SpecCode { code: "XTSE3058", family: "xt", gloss: "An xsl:override child is not homonymous with any component of the used package." },
    SpecCode { code: "XTSE3060", family: "xt", gloss: "The component an xsl:override declaration refers to has a visibility other than public or abstract." },
    SpecCode { code: "XTSE3070", family: "xt", gloss: "The signature of an overriding component is not compatible with the component it overrides." },
    SpecCode { code: "XTSE3080", family: "xt", gloss: "A top-level package (as distinct from a library package) contains a component whose visibility is abstract." },
    SpecCode { code: "XTSE3085", family: "xt", gloss: "An xsl:package with declared-modes=\"yes\" refers to a mode (explicitly, or the unnamed mode implicitly) that it neither declares with xsl:mode nor accepts from a used package." },
    SpecCode { code: "XTSE3087", family: "xt", gloss: "More than one xsl:global-context-item declaration within one stylesheet module, or inconsistent declarations across modules." },
    SpecCode { code: "XTSE3088", family: "xt", gloss: "xsl:context-item has both an `as` attribute and use=\"absent\"." },
    SpecCode { code: "XTSE3089", family: "xt", gloss: "xsl:global-context-item has both an `as` attribute and use=\"absent\"." },
    SpecCode { code: "XTSE3105", family: "xt", gloss: "A template rule in a mode declared typed=\"strict\" has a match pattern whose leading element-axis EQName names no global element declaration in the in-scope schema components." },
    SpecCode { code: "XTSE3120", family: "xt", gloss: "xsl:break/xsl:next-iteration appears outside tail position in an xsl:iterate body." },
    SpecCode { code: "XTSE3125", family: "xt", gloss: "xsl:break/xsl:on-completion cannot have both select and body." },
    SpecCode { code: "XTSE3130", family: "xt", gloss: "An xsl:with-param of xsl:next-iteration names no xsl:param of the innermost containing xsl:iterate." },
    SpecCode { code: "XTSE3140", family: "xt", gloss: "Static error if the select attribute of the xsl:try element is present and the element has children other than xsl:catch and xsl:fallback elements." },
    SpecCode { code: "XTSE3150", family: "xt", gloss: "Static error if the select attribute of the xsl:catch element is present unless the element has empty content." },
    SpecCode { code: "XTSE3155", family: "xt", gloss: "An xsl:function with no xsl:param children has a streamability attribute with a value other than unclassified." },
    SpecCode { code: "XTSE3185", family: "xt", gloss: "xsl:sequence, xsl:on-empty or xsl:on-non-empty has both a select attribute and a sequence constructor." },
    SpecCode { code: "XTSE3190", family: "xt", gloss: "Two sibling xsl:merge-source elements have the same name." },
    SpecCode { code: "XTSE3195", family: "xt", gloss: "An xsl:merge-source combines for-each-item with for-each-source, use-accumulators or streamable, or has use-accumulators without for-each-source." },
    SpecCode { code: "XTSE3200", family: "xt", gloss: "An xsl:merge-key element with a select attribute has non-empty content." },
    SpecCode { code: "XTSE3280", family: "xt", gloss: "xsl:map-entry has both a select attribute and content." },
    SpecCode { code: "XTSE3300", family: "xt", gloss: "A use-accumulators list contains an invalid token, a duplicate, #all beside another value, or a name that is not a declared-streamable accumulator visible in the package." },
    SpecCode { code: "XTSE3350", family: "xt", gloss: "A package contains two or more non-hidden accumulators with the same expanded QName and the same import precedence, and none at a higher precedence." },
    SpecCode { code: "XTSE3355", family: "xt", gloss: "An xsl:accumulator-rule specifies capture=\"yes\" without phase=\"end\" (spec:xslt-40#capturing-accumulators “Capturing Accumulators”)." },
    SpecCode { code: "XTSE3430", family: "xt", gloss: "A package contains a construct declared streamable that is not guaranteed-streamable by the streamability analysis." },
    SpecCode { code: "XTSE3440", family: "xt", gloss: "A template rule inside xsl:override names #all or the unnamed mode (explicitly, via #default, or by omitting mode=)." },
    SpecCode { code: "XTSE3450", family: "xt", gloss: "Static error if a variable declared with static=\"yes\" is inconsistent with another static variable of the same name that is declared earlier in stylesheet tree order and that has lower import precedence." },
    SpecCode { code: "XTSE3460", family: "xt", gloss: "xsl:apply-imports in a template rule declared within xsl:override." },
    SpecCode { code: "XTSE3470", family: "xt", gloss: "The current-merge-group function is used within a pattern." },
    SpecCode { code: "XTSE3500", family: "xt", gloss: "The current-merge-key function is used within a pattern." },
    SpecCode { code: "XTSE3520", family: "xt", gloss: "A parameter to xsl:iterate is implicitly mandatory." },
    SpecCode { code: "XTSE4005", family: "xt", gloss: "An xsl:mode declaration with one or more xsl:template children has no name attribute (XSLT 4.0 enclosing modes)." },
    SpecCode { code: "XTSE4010", family: "xt", gloss: "An xsl:mode declaration has a child xsl:template with a name attribute, with a mode attribute, or with no match attribute (XSLT 4.0)." },
    SpecCode { code: "XTSE4015", family: "xt", gloss: "An enclosing xsl:mode, or one of its child xsl:template elements, has a default-mode attribute differing from the mode's name (XSLT 4.0)." },
    SpecCode { code: "XTSE4020", family: "xt", gloss: "A package contains an enclosing xsl:mode and an xsl:template outside it that references that mode in its mode attribute (XSLT 4.0)." },
    SpecCode { code: "XTSE4025", family: "xt", gloss: "A package contains an enclosing xsl:mode and a second xsl:mode with the same name and the same import precedence (XSLT 4.0)." },
    SpecCode { code: "XTSE4030", family: "xt", gloss: "A package contains two xsl:item-type or xsl:record-type declarations having the same name and the same import precedence (XSLT 4.0)." },
    SpecCode { code: "XTSE4035", family: "xt", gloss: "An item type named N contains in its as attribute a reference to N, or to an item type that references N directly or indirectly (XSLT 4.0)." },
    SpecCode { code: "XTSE4040", family: "xt", gloss: "A template rule has an as attribute S and is applicable to a mode declared with an as attribute T, and S is not a subtype of T (XSLT 4.0)." },
    SpecCode { code: "XTSE4045", family: "xt", gloss: "The value of an [xsl:]schema-role in a stylesheet package does not match the value of the role attribute on some xsl:import-schema element in the same package (XSLT 4.0)." },
    SpecCode { code: "XTTE0505", family: "xt", gloss: "The result of evaluating an xsl:template's sequence constructor does not match the template's declared `as` type. XSLT 3.0 §6.1: \"It is a type error if the result of evaluating the sequence constructor cannot be converted to the required type\". Declared, NOT yet raised — xsl:template/@as performs no conversion at all in this engine (measured 2026-08-30 against Saxon, 3 cells NO-ERROR vs XTTE0505; chipped as task_6f2620af, a different judgment from the code-assignment arc that found it)." },
    SpecCode { code: "XTTE0510", family: "xt", gloss: "xsl:apply-templates with no select attribute evaluated when the context item is not a node." },
    SpecCode { code: "XTTE0570", family: "xt", gloss: "Value does not match the declared `as` type." },
    SpecCode { code: "XTTE0590", family: "xt", gloss: "Conversion of a supplied parameter value to its required type fails; also reused when a supplied context item does not match xsl:context-item / xsl:global-context-item's declared type." },
    SpecCode { code: "XTTE0600", family: "xt", gloss: "A parameter's DEFAULT value does not match its declared `as` type. NOT AN XSLT 3.0 CODE — a plain substring search over specs/xslt-rec30.xml finds nothing; it is XSLT 2.0's: \"If a default value is given explicitly, that is, if there is either a select attribute or a non-empty sequence constructor, then it is a type error if the default value cannot be converted to the required type, using the function conversion rules\". Adopted for 3.0 too on three agreeing warrants — XSLT30TS pins it (tests/misc/error/error-0600a.xsl), Saxon raises it for a 3.0 stylesheet and is internally consistent (with-param -> XTTE0590, param default -> XTTE0600), and XTTE0590's own wording is \"the SUPPLIED value of a parameter\", which a default is not. Raised via COERCE-DEFAULT-PARAM-FOR-AS." },
    SpecCode { code: "XTTE0780", family: "xt", gloss: "The result of an xsl:function does not match the function's declared `as` type. XSLT 3.0 assigns this code to the FUNCTION RESULT specifically, where XTTE0570 is the VARIABLE's: \"If the as attribute [of xsl:function] is specified, then the result evaluated by the sequence constructor ... is converted to the required type, using the function conversion rules. It is a type error if this conversion fails\". RAISED since 2026-08-30: APPLY-USER-XSL-FUNCTION binds *AS-CONVERSION-CODE* to it around the shared COERCE-PARAM-VALUE-FOR-AS, arbitrated against Saxon-HE 12.9 (3 cells, all three failure modes)." },
    SpecCode { code: "XTTE0945", family: "xt", gloss: "xsl:copy with no `select` evaluated when the context item is absent." },
    SpecCode { code: "XTTE0950", family: "xt", gloss: "xsl:copy or xsl:copy-of with validation=\"preserve\" copies a node with namespace-sensitive content (a typed value holding xs:QName or xs:NOTATION) under copy-namespaces=\"no\", or such an attribute without its parent element." },
    SpecCode { code: "XTTE0990", family: "xt", gloss: "xsl:number with no value or select attribute is evaluated when the context item is not a node." },
    SpecCode { code: "XTTE1000", family: "xt", gloss: "xsl:number: the result of evaluating the select attribute is anything other than a single node." },
    SpecCode { code: "XTTE1020", family: "xt", gloss: "xsl:sort: a sort key value is a sequence of more than one item (XSLT 3.0 §13.1.3; XSLT 1.0 behaviour would take the first)." },
    SpecCode { code: "XTTE1100", family: "xt", gloss: "group-adjacent did not yield exactly one grouping key." },
    SpecCode { code: "XTTE1120", family: "xt", gloss: "group-starting-with/group-ending-with population is not nodes." },
    SpecCode { code: "XTTE1510", family: "xt", gloss: "validation=strict: schema validity assessment found the constructed node invalid." },
    SpecCode { code: "XTTE1512", family: "xt", gloss: "validation=strict: no matching top-level declaration in the schema." },
    SpecCode { code: "XTTE1515", family: "xt", gloss: "validation=lax: schema validity assessment found the constructed node invalid." },
    SpecCode { code: "XTTE1535", family: "xt", gloss: "xsl:copy or xsl:copy-of's type attribute refers to a complex type definition and an item being copied is an attribute node." },
    SpecCode { code: "XTTE1540", family: "xt", gloss: "type= names a type the constructed element/attribute fails schema validity assessment against." },
    SpecCode { code: "XTTE1545", family: "xt", gloss: "A constructed attribute cannot be validated against a type derived from xs:QName or xs:NOTATION." },
    SpecCode { code: "XTTE1550", family: "xt", gloss: "A validated document node's children are not exactly one element, no text, and any comments and processing instructions." },
    SpecCode { code: "XTTE1555", family: "xt", gloss: "When validating a document node, document-level constraints (such as ID/IDREF constraints) are not satisfied." },
    SpecCode { code: "XTTE2230", family: "xt", gloss: "An item selected by a merge key in one input sequence is not comparable using the XPath le operator with one selected by the corresponding key in another." },
    SpecCode { code: "XTTE3090", family: "xt", gloss: "A required context item (xsl:context-item use=\"required\") was not supplied to a template invoked by name." },
    SpecCode { code: "XTTE3100", family: "xt", gloss: "xsl:apply-templates in a mode declared typed=\"yes\", \"strict\" or \"lax\" selected an element or attribute whose type annotation is xs:untyped or xs:untypedAtomic." },
    SpecCode { code: "XTTE3110", family: "xt", gloss: "xsl:apply-templates in a mode declared typed=\"no\" selected an element or attribute whose type annotation is anything other than xs:untyped or xs:untypedAtomic." },
    SpecCode { code: "XTTE3165", family: "xt", gloss: "xsl:evaluate: the with-params expression is not a single map of type map(xs:QName, item()*)." },
    SpecCode { code: "XTTE3170", family: "xt", gloss: "xsl:evaluate: the namespace-context expression is not a single node." },
    SpecCode { code: "XTTE3180", family: "xt", gloss: "xsl:copy/@select selected more than one item." },
    SpecCode { code: "XTTE3210", family: "xt", gloss: "xsl:evaluate: the result does not match the `as` type." },
    SpecCode { code: "XTTE3360", family: "xt", gloss: "fn:accumulator-before/after called when the context item is not a node, or is an attribute/namespace node." },
    SpecCode { code: "XTTE3375", family: "xt", gloss: "xsl:map content is not a sequence of maps, or a map-entry key is not one atomic value." },
    SpecCode { code: "XTTE4060", family: "xt", gloss: "An xsl:array instruction with a for-each attribute includes JNode items mixed (in the same array member) with non-JNode items (XSLT 4.0)." },
    SpecCode { code: "XUDY0009", family: "xu", gloss: "In a replace expression where value of is not specified, it is a dynamic error if the node returned by the target expression does not have a parent." },
    SpecCode { code: "XUDY0014", family: "xu", gloss: "In a copy modify expression, it is a dynamic error if the modify clause modifies any node that was not created by the copy clause." },
    SpecCode { code: "XUDY0015", family: "xu", gloss: "It is a dynamic error if any node is the target of more than one rename expression within the same query." },
    SpecCode { code: "XUDY0016", family: "xu", gloss: "It is a dynamic error if any node is the target of more than one replace expression (without value of being specified) within the same query." },
    SpecCode { code: "XUDY0017", family: "xu", gloss: "It is a dynamic error if any node is the target of more than one replace value of expression within the same query." },
    SpecCode { code: "XUDY0021", family: "xu", gloss: "It is a dynamic error if the XDM instance that would result from applying all the updates in a query violates any constraint specified in [XQuery and XPath Data Model (XDM) 3.0]. In this case, none of the updates in the query are made effective." },
    SpecCode { code: "XUDY0023", family: "xu", gloss: "It is a dynamic error if an insert, replace, or rename expression affects an element node by introducing a new namespace binding that conflicts with one of its existing namespace bindings." },
    SpecCode { code: "XUDY0024", family: "xu", gloss: "It is a dynamic error if the effect of a set of updating expressions is to introduce conflicting namespace bindings into an element node." },
    SpecCode { code: "XUDY0027", family: "xu", gloss: "It is a dynamic error if the target expression of an insert, replace, or rename expression evaluates to an empty sequence." },
    SpecCode { code: "XUDY0029", family: "xu", gloss: "In an insert expression where before or after is specified, it is a dynamic error if the node returned by the target expression does not have a parent." },
    SpecCode { code: "XUDY0030", family: "xu", gloss: "It is a dynamic error if an insert expression specifies the insertion of an attribute node before or after a child of a document node." },
    SpecCode { code: "XUDY0031", family: "xu", gloss: "It is a dynamic error if multiple calls to fn:put in the same snapshot specify the same URI (after resolution of relative URIs)." },
    SpecCode { code: "XUDY0037", family: "xu", gloss: "It is a dynamic error if the pending update list returned by the modify expression of a CopyModifyExpr or TransformWithExpr contains a upd:put update primitive." },
    SpecCode { code: "XUDY0038", family: "xu", gloss: "It is a dynamic error if the function returned by the PrimaryExpr of a dynamic function invocation is an updating function, and the dynamic function invocation is not a partial function application." },
    SpecCode { code: "XUST0001", family: "xu", gloss: "It is a static error if an updating expression is used where the expression category rules prohibit it." },
    SpecCode { code: "XUST0003", family: "xu", gloss: "It is a static error if a Prolog contains more than one revalidation declaration." },
    SpecCode { code: "XUST0026", family: "xu", gloss: "It is a static error if a revalidation declaration in a Prolog specifies a revalidation mode that is not supported by the current implementation." },
    SpecCode { code: "XUST0032", family: "xu", gloss: "It is a static error if an %updating or %simple annotation is used on a VarDecl." },
    SpecCode { code: "XUST0033", family: "xu", gloss: "It is a static error to use more than one %updating or %simple annotation in a given annotation set." },
    SpecCode { code: "XUTY0004", family: "xu", gloss: "It is a type error if the insertion sequence of an insert expression contains an attribute node following a node that is not an attribute node." },
    SpecCode { code: "XUTY0005", family: "xu", gloss: "In an insert expression where into, as first into, or as last into is specified, it is a type error if the target expression returns a non-empty result that does not consist of a single element or document node." },
    SpecCode { code: "XUTY0006", family: "xu", gloss: "In an insert expression where before or after is specified, it is a type error if the target expression returns a non-empty result that does not consist of a single element, text, comment, or processing instruction node." },
    SpecCode { code: "XUTY0007", family: "xu", gloss: "It is a type error if the target expression of a delete expression does not return a sequence of zero or more nodes." },
    SpecCode { code: "XUTY0008", family: "xu", gloss: "In a replace expression, it is a type error if the target expression returns a non-empty result that does not consist of a single element, attribute, text, comment, or processing instruction node." },
    SpecCode { code: "XUTY0010", family: "xu", gloss: "In a replace expression where value of is not specified and the target is an element, text, comment, or processing instruction node, it is a type error if the replacement sequence does not consist of zero or more element, text, comment, or processing instruction nodes." },
    SpecCode { code: "XUTY0011", family: "xu", gloss: "In a replace expression where value of is not specified and the target is an attribute node, it is a type error if the replacement sequence does not consist of zero or more attribute nodes." },
    SpecCode { code: "XUTY0012", family: "xu", gloss: "In a rename expression, it is a type error if the target expression returns a non-empty result that does not consist of a single element, attribute, or processing instruction node." },
    SpecCode { code: "XUTY0013", family: "xu", gloss: "In a copy modify expression, it is a type error if a source expression in the copy clause does not return a single node." },
    SpecCode { code: "XUTY0022", family: "xu", gloss: "It is a type error if an insert expression specifies the insertion of an attribute node into a document node." },
];

/// The declared code spelled CODE, if any.
pub fn spec_code(code: &str) -> Option<&'static SpecCode> {
    SPEC_CODES.iter().find(|c| c.code == code)
}

/// The codes as constants, so a kernel site names one by identifier.
pub mod codes {
    /// Under *STRICT-READINGS*, a schema holding an XSD 1.1 assertion (xs:assert or xs:assertion), which this processor does not evaluate, is refused (DOM:+SKIPPED-REC-FEATURES+ :xsd-assertions).
    pub const CXSR0001: &str = "CXSR0001";
    /// Under *STRICT-READINGS*, a schema holding an identity constraint (xs:unique, xs:key, xs:keyref) whose selector or field is outside the restricted XPath of XSD 1.1 Part 1 §3.11.6, or names an unresolved prefix or refer, or a refer that names no key or unique, is refused (DOM:+SKIPPED-REC-FEATURES+ :xsd-identity-constraint-paths).
    pub const CXSR0002: &str = "CXSR0002";
    /// Under *STRICT-READINGS*, a schema holding an identity constraint (xs:unique, xs:key, xs:keyref) whose selector or field has a step in the xmlns namespace, which selects nothing, is refused (DOM:+SKIPPED-REC-FEATURES+ :xsd-identity-constraint-xmlns-steps).
    pub const CXSR0003: &str = "CXSR0003";
    /// fn:apply supplied the wrong number of arguments.
    pub const FOAP0001: &str = "FOAP0001";
    /// Division by zero (exact-typed operands).
    pub const FOAR0001: &str = "FOAR0001";
    /// Numeric operation overflow or underflow.
    pub const FOAR0002: &str = "FOAR0002";
    /// Array index out of bounds.
    pub const FOAY0001: &str = "FOAY0001";
    /// Negative array length requested.
    pub const FOAY0002: &str = "FOAY0002";
    /// Invalid lexical value: a value has the lexical form of neither a QName nor a URI where one is required (fn:QName, fn:resolve-QName), OR a float/double NaN/INF/-INF is cast to xs:decimal or to the xs:integer family (F&O 18.1.2.3, 18.1.2.4).
    pub const FOCA0002: &str = "FOCA0002";
    /// NaN supplied as a float/double value in a context that forbids it.
    pub const FOCA0005: &str = "FOCA0005";
    /// Codepoint not valid.
    pub const FOCH0001: &str = "FOCH0001";
    /// Unsupported collation.
    pub const FOCH0002: &str = "FOCH0002";
    /// Unsupported normalization form.
    pub const FOCH0003: &str = "FOCH0003";
    /// Raised by fn:char if the supplied character name is not recognized, or if it represents a codepoint that is not a permitted character.
    pub const FOCH0005: &str = "FOCH0005";
    /// CSV data does not conform to the required grammar (F&O 4.0).
    pub const FOCV0001: &str = "FOCV0001";
    /// A CSV separator, quote character or comment marker is not one character, is a newline, or has two roles (F&O 4.0).
    pub const FOCV0002: &str = "FOCV0002";
    /// A column name passed to a parsed CSV's get function is not in its column index (F&O 4.0).
    pub const FOCV0004: &str = "FOCV0004";
    /// No context document: fn:id, fn:idref or fn:element-with-id given a node whose tree's root is not a document node.
    pub const FODC0001: &str = "FODC0001";
    /// Error retrieving a resource.
    pub const FODC0002: &str = "FODC0002";
    /// Raised (optionally) by fn:doc and fn:doc-available if the argument is not a valid URI reference.
    pub const FODC0005: &str = "FODC0005";
    /// String passed to fn:parse-xml is not well-formed.
    pub const FODC0006: &str = "FODC0006";
    /// Raised by fn:parse-xml if DTD validation is requested and the supplied string has no DTD or is not valid against the DTD (and by fn:doc and fn:document likewise, F&O 4.0).
    pub const FODC0007: &str = "FODC0007";
    /// Raised when the xsd-validation option to fn:parse-xml is supplied, and the value is not one of the permitted values; for example if the option type Q{U}NNN is used, and Q{U}NNN does not identify a type in the static context.
    pub const FODC0008: &str = "FODC0008";
    /// String passed to fn:parse-html is not a well-formed HTML document (F&O 4.0).
    pub const FODC0011: &str = "FODC0011";
    /// Raised when the options supplied to functions such as fn:doc or fn:parse-xml request features that are not available, for example DTD validation or XInclude processing.
    pub const FODC0013: &str = "FODC0013";
    /// Raised by fn:parse-xml if XSD validation is requested and the XML document represented by the supplied string is not valid against the relevant XSD schema (and by fn:doc likewise, F&O 4.0).
    pub const FODC0014: &str = "FODC0014";
    /// Unable to compile schema for fn:xsd-validator (F&O 4.0).
    pub const FODC0015: &str = "FODC0015";
    /// Raised by (for example) fn:doc and fn:parse-xml if external resources are required (such as external entities) and the trust-external option is not set to true.
    pub const FODC0016: &str = "FODC0016";
    /// Unknown decimal format name.
    pub const FODF1280: &str = "FODF1280";
    /// This error is raised if a decimal format value supplied to fn:format-number is not valid for the associated property, or if the properties of the decimal format resulting from a supplied map do not have distinct values (F&O 4.0).
    pub const FODF1290: &str = "FODF1290";
    /// Invalid fn:format-number picture string.
    pub const FODF1310: &str = "FODF1310";
    /// Overflow/underflow in date/time arithmetic.
    pub const FODT0001: &str = "FODT0001";
    /// Overflow/underflow in duration arithmetic.
    pub const FODT0002: &str = "FODT0002";
    /// Invalid timezone value.
    pub const FODT0003: &str = "FODT0003";
    /// No timezone data available for the given date/time and place (F&O 4.0, fn:civil-timezone).
    pub const FODT0004: &str = "FODT0004";
    /// Invalid combination of date/time fields (F&O 4.0, fn:build-dateTime).
    pub const FODT0005: &str = "FODT0005";
    /// Unidentified error (fn:error with no arguments).
    pub const FOER0000: &str = "FOER0000";
    /// Invalid date/time formatting picture string.
    pub const FOFD1340: &str = "FOFD1340";
    /// Component specifier not available in picture.
    pub const FOFD1350: &str = "FOFD1350";
    /// Unknown hash algorithm: not one the implementation supports (F&O 4.0).
    pub const FOHA0001: &str = "FOHA0001";
    /// JSON syntax error.
    pub const FOJS0001: &str = "FOJS0001";
    /// Duplicate key in JSON, with duplicates=reject.
    pub const FOJS0003: &str = "FOJS0003";
    /// Invalid option for a JSON function.
    pub const FOJS0005: &str = "FOJS0005";
    /// Invalid XML representation of JSON.
    pub const FOJS0006: &str = "FOJS0006";
    /// fn:xml-to-json: a string labeled escaped="true", or a key labeled escaped-key="true", contains an invalid JSON escape sequence (F&O 3.1 §17.5.4).
    pub const FOJS0007: &str = "FOJS0007";
    /// Cannot convert element to map: the selected layout is unsuitable for the element, or the plan makes it an error (F&O 4.0).
    pub const FOJS0008: &str = "FOJS0008";
    /// Cannot convert map to element (F&O 4.0).
    pub const FOJS0009: &str = "FOJS0009";
    /// Value not convertible to the type its conversion plan prescribes (F&O 4.0).
    pub const FOJS0010: &str = "FOJS0010";
    /// No namespace binding found for prefix.
    pub const FONS0004: &str = "FONS0004";
    /// Base URI not defined in the static context.
    pub const FONS0005: &str = "FONS0005";
    /// Raised by fn:path if the node supplied in the origin option is not an ancestor of the $node whose relative path is required.
    pub const FOPA0001: &str = "FOPA0001";
    /// Raised by fn:load-xquery-module if the supplied module URI is zero-length.
    pub const FOQM0001: &str = "FOQM0001";
    /// Raised by fn:load-xquery-module if no module can be found with the supplied module URI.
    pub const FOQM0002: &str = "FOQM0002";
    /// Raised by fn:load-xquery-module if a static error (including a statically-detected type error) is encountered when processing the library module.
    pub const FOQM0003: &str = "FOQM0003";
    /// Raised by fn:load-xquery-module if a value is supplied for the initial context item or for an external variable, and the value does not conform to the required type declared in the dynamically loaded module.
    pub const FOQM0005: &str = "FOQM0005";
    /// Raised by fn:load-xquery-module if no XQuery processor is available supporting the requested XQuery version (or if none is available at all).
    pub const FOQM0006: &str = "FOQM0006";
    /// Invalid value for cast or constructor.
    pub const FORG0001: &str = "FORG0001";
    /// Invalid argument to fn:resolve-uri.
    pub const FORG0002: &str = "FORG0002";
    /// fn:zero-or-one called with a sequence of more than one item.
    pub const FORG0003: &str = "FORG0003";
    /// fn:one-or-more called with an empty sequence.
    pub const FORG0004: &str = "FORG0004";
    /// fn:exactly-one called with a sequence of other than one item.
    pub const FORG0005: &str = "FORG0005";
    /// Effective boolean value undefined for this operand.
    pub const FORG0006: &str = "FORG0006";
    /// Raised by fn:dateTime if the two arguments both have timezones and the timezones are different.
    pub const FORG0008: &str = "FORG0008";
    /// Raised when the input to fn:parse-ietf-date does not match the prescribed grammar, or when it represents an invalid date/time such as 31 February.
    pub const FORG0010: &str = "FORG0010";
    /// Raised when the radix supplied to fn:parse-integer is not in the range 2 to 36.
    pub const FORG0011: &str = "FORG0011";
    /// Raised when the digits in the string supplied to fn:parse-integer are not in the range appropriate to the chosen radix.
    pub const FORG0012: &str = "FORG0012";
    /// Invalid regular-expression flags.
    pub const FORX0001: &str = "FORX0001";
    /// Invalid regular expression.
    pub const FORX0002: &str = "FORX0002";
    /// Regular expression matches the zero-length string.
    pub const FORX0003: &str = "FORX0003";
    /// Invalid replacement string.
    pub const FORX0004: &str = "FORX0004";
    /// Raised by fn:data, or by implicit atomization, if applied to a node with no typed value, the main example being an element validated against a complex type that defines it to have element-only content.
    pub const FOTY0012: &str = "FOTY0012";
    /// A map has no typed value; it cannot be atomized.
    pub const FOTY0013: &str = "FOTY0013";
    /// A function item has no string value.
    pub const FOTY0014: &str = "FOTY0014";
    /// A function item cannot be compared with fn:deep-equal.
    pub const FOTY0015: &str = "FOTY0015";
    /// It is a dynamic error if the first operand of fn:put is not a node of a supported kind.
    pub const FOUP0001: &str = "FOUP0001";
    /// It is a dynamic error if the second operand of fn:put is not a valid lexical representation of the xs:anyURI type.
    pub const FOUP0002: &str = "FOUP0002";
    /// Selected node does not belong to the supplied value (fn:update, F&O 4.0).
    pub const FOUP0003: &str = "FOUP0003";
    /// Invalid replacement (fn:update, F&O 4.0).
    pub const FOUP0004: &str = "FOUP0004";
    /// A URI's authority has an open square bracket with no close square bracket (F&O 4.0).
    pub const FOUR0001: &str = "FOUR0001";
    /// Cannot read a resource for fn:unparsed-text.
    pub const FOUT1170: &str = "FOUT1170";
    /// Cannot decode resource content.
    pub const FOUT1190: &str = "FOUT1190";
    /// A dynamic error is raised if $encoding is absent and the processor cannot infer the encoding using external information and the encoding is not UTF-8.
    pub const FOUT1200: &str = "FOUT1200";
    /// fn:transform: no suitable XSLT processor is available, or its API does not support a requested feature (F&O 3.1 §16.3.2).
    pub const FOXT0001: &str = "FOXT0001";
    /// fn:transform: an error in the supplied options, such as two mutually exclusive ones (F&O 3.1 §16.3.2).
    pub const FOXT0002: &str = "FOXT0002";
    /// Invalid options passed to a function.
    pub const FOXX0001: &str = "FOXX0001";
    /// Sequence normalization: an attribute node, a namespace node or a function item in the sequence to serialize.
    pub const SENR0001: &str = "SENR0001";
    /// doctype-system, or standalone other than omit, with a result whose root has text-node children or more than one element child.
    pub const SEPM0004: &str = "SEPM0004";
    /// omit-xml-declaration=yes with standalone other than omit, or with a version other than 1.0 and a doctype-system.
    pub const SEPM0009: &str = "SEPM0009";
    /// The xml or xhtml output method with undeclare-prefixes=yes and version 1.0: prefix undeclaration is not possible in Namespaces in XML 1.0.
    pub const SEPM0010: &str = "SEPM0010";
    /// A serialization parameter value is invalid for its defined domain.
    pub const SEPM0016: &str = "SEPM0016";
    /// A serialization parameter document is not an output:serialization-parameters instance.
    pub const SEPM0017: &str = "SEPM0017";
    /// The use-character-maps setting extracted from a serialization-parameters instance maps a character to more than one string.
    pub const SEPM0018: &str = "SEPM0018";
    /// A serialization-parameters instance specifies the value of the same parameter more than once.
    pub const SEPM0019: &str = "SEPM0019";
    /// The serialized result would not be well-formed under the requested XML version: a C0 control character under version 1.0.
    pub const SERE0006: &str = "SERE0006";
    /// A character cannot be represented in the output encoding where a character reference is not allowed.
    pub const SERE0008: &str = "SERE0008";
    /// normalization-form is fully-normalized and a relevant construct of the result begins with a composing character.
    pub const SERE0012: &str = "SERE0012";
    /// The html output method below HTML5 with a control character HTML does not permit.
    pub const SERE0014: &str = "SERE0014";
    /// The html output method with `>' inside a processing instruction.
    pub const SERE0015: &str = "SERE0015";
    /// JSON output method: a numeric value (NaN, INF) cannot be represented as a JSON number.
    pub const SERE0020: &str = "SERE0020";
    /// JSON output method: an item of a type the method does not serialize (a function item).
    pub const SERE0021: &str = "SERE0021";
    /// JSON output method: two keys of a map have the same string value and allow-duplicate-names is no.
    pub const SERE0022: &str = "SERE0022";
    /// JSON output method: a sequence of more than one item cannot be one JSON value.
    pub const SERE0023: &str = "SERE0023";
    /// Canonicalization failed: the output is not a well-formed XML document, or it binds a relative namespace URI (Serialization 4.0).
    pub const SERE0024: &str = "SERE0024";
    /// It is an error if the value being serialized using the CSV output method is not a supported CSV structure; in particular, if it is neither a map containing a rows entry nor a sequence of arrays, or if a member of a row array is not a single atomic item (Serialization 4.0).
    pub const SERE0025: &str = "SERE0025";
    /// The serializer does not support the requested encoding.
    pub const SESU0007: &str = "SESU0007";
    /// The serializer does not support the requested normalization form.
    pub const SESU0011: &str = "SESU0011";
    /// The serializer does not support the requested XML or HTML version.
    pub const SESU0013: &str = "SESU0013";
    /// Dynamic error (unclassified).
    pub const XPDY0000: &str = "XPDY0000";
    /// Context item is absent.
    pub const XPDY0002: &str = "XPDY0002";
    /// Operand of `treat as` does not match the type.
    pub const XPDY0050: &str = "XPDY0050";
    /// Implementation-defined limit exceeded.
    pub const XPDY0130: &str = "XPDY0130";
    /// Expression is not a valid instance of the grammar.
    pub const XPST0003: &str = "XPST0003";
    /// Inferred static type is empty-sequence() for an expression other than () or data(()).
    pub const XPST0005: &str = "XPST0005";
    /// Reference to an undeclared name (variable or type).
    pub const XPST0008: &str = "XPST0008";
    /// Function name and arity do not match any in-scope signature.
    pub const XPST0017: &str = "XPST0017";
    /// It is a static error if two fields in a record declaration have the same name.
    pub const XPST0021: &str = "XPST0021";
    /// It is a static error if a recursive record type cannot be instantiated (typically because it contains a self-reference that is neither optional nor emptiable). Processors are not required to detect this error.
    pub const XPST0023: &str = "XPST0023";
    /// Unknown atomic type name in a sequence type.
    pub const XPST0051: &str = "XPST0051";
    /// Cast/castable target must not be xs:NOTATION, xs:anySimpleType or xs:anyAtomicType.
    pub const XPST0080: &str = "XPST0080";
    /// Namespace prefix cannot be resolved.
    pub const XPST0081: &str = "XPST0081";
    /// It is a static error if a key type named in a TypedMapType is not a generalized atomic type.
    pub const XPST0152: &str = "XPST0152";
    /// It is a static error if a URIQualifiedName includes a prefix but no URI.
    pub const XPST0154: &str = "XPST0154";
    /// Type error: value does not match the required type.
    pub const XPTY0004: &str = "XPTY0004";
    /// The last step of a path yielded both nodes and non-nodes.
    pub const XPTY0018: &str = "XPTY0018";
    /// Result of a non-final path step contains a non-node.
    pub const XPTY0019: &str = "XPTY0019";
    /// Context item for an axis step is not a node.
    pub const XPTY0020: &str = "XPTY0020";
    /// Function conversion: xs:untypedAtomic is not converted to xs:QName or xs:NOTATION (3.1.5.2).
    pub const XPTY0117: &str = "XPTY0117";
    /// It is a dynamic error if any attribute of a constructed element does not have a name that is distinct from the names of all other attributes of the constructed element.
    pub const XQDY0025: &str = "XQDY0025";
    /// It is a dynamic error if the result of the content expression of a computed processing instruction constructor contains the string "?>".
    pub const XQDY0026: &str = "XQDY0026";
    /// In a validate expression, it is a dynamic error if the root element information item in the PSVI resulting from validation does not have the expected validity property: valid if validation mode is strict, or either valid or notKnown if validation mode is lax.
    pub const XQDY0027: &str = "XQDY0027";
    /// It is a dynamic error if the value of the name expression in a computed processing instruction constructor cannot be cast to the type xs:NCName.
    pub const XQDY0041: &str = "XQDY0041";
    /// It is a dynamic error the node-name of a node constructed by a computed attribute constructor has any of the following properties: Its namespace prefix is xmlns. It has no namespace prefix and its local name is xmlns. Its namespace URI is http://www.w3.org/2000/xmlns/. Its namespace prefix is xml and its namespace URI is not http://www.w3.org/XML/1998/namespace. Its namespace prefix is other than xml and its namespace URI is http://www.w3.org/XML/1998/namespace.
    pub const XQDY0044: &str = "XQDY0044";
    /// It is a dynamic error if a cycle is encountered in the definition of a module's dynamic context components, for example because of a cycle in variable declarations.
    pub const XQDY0054: &str = "XQDY0054";
    /// It is a dynamic error if the operand of a validate expression is a document node whose children do not consist of exactly one element node and zero or more comment and processing instruction nodes, in any order.
    pub const XQDY0061: &str = "XQDY0061";
    /// It is a dynamic error if the value of the name expression in a computed processing instruction constructor is equal to "XML" (in any combination of upper and lower case).
    pub const XQDY0064: &str = "XQDY0064";
    /// It is a dynamic error if the result of the content expression of a computed comment constructor contains two adjacent hyphens or ends with a hyphen.
    pub const XQDY0072: &str = "XQDY0072";
    /// It is a dynamic error if the value of the name expression in a computed element or attribute constructor cannot be converted to an expanded QName (for example, because it contains a namespace prefix not found in statically known namespaces.)
    pub const XQDY0074: &str = "XQDY0074";
    /// It is a dynamic error if the element validated by a validate statement does not have a top-level element declaration in the in-scope element declarations, if validation mode is strict.
    pub const XQDY0084: &str = "XQDY0084";
    /// It is a dynamic error if the node-name of a node constructed by a computed element constructor has any of the following properties: Its namespace prefix is xmlns. Its namespace URI is http://www.w3.org/2000/xmlns/. Its namespace prefix is xml and its namespace URI is not http://www.w3.org/XML/1998/namespace. Its namespace prefix is other than xml and its namespace URI is http://www.w3.org/XML/1998/namespace.
    pub const XQDY0096: &str = "XQDY0096";
    /// An error is raised if a computed namespace constructor attempts to do any of the following: Bind the prefix xml to some namespace URI other than http://www.w3.org/XML/1998/namespace. Bind a prefix other than xml to the namespace URI http://www.w3.org/XML/1998/namespace. Bind the prefix xmlns to any namespace URI. Bind a prefix to the namespace URI http://www.w3.org/2000/xmlns/. Bind any prefix (including the empty prefix) to a zero-length namespace URI.
    pub const XQDY0101: &str = "XQDY0101";
    /// In an element constructor, if two or more namespace bindings in the in-scope bindings would have the same prefix, then an error is raised if they have different URIs; if they would have the same prefix and URI, duplicate bindings are ignored. If the name of an element in an element constructor is in no namespace, creating a default namespace for that element using a computed namespace constructor is an error.
    pub const XQDY0102: &str = "XQDY0102";
    /// Duplicate key in a map constructor.
    pub const XQDY0137: &str = "XQDY0137";
    /// It is a static error if the set of definitions contained in all schemas imported by a Prolog do not satisfy the conditions for schema validity specified in Sections 3 and 5 of Part 1 of [XML Schema 1.0] or [XML Schema 1.1] --i.e., each definition must be valid, complete, and unique.
    pub const XQST0012: &str = "XQST0012";
    /// It is a static error if a namespace declaration attribute contains an EnclosedExpr.
    pub const XQST0022: &str = "XQST0022";
    /// It is a static error if the version number specified in a version declaration is not supported by the implementation.
    pub const XQST0031: &str = "XQST0031";
    /// A static error is raised if a Prolog contains more than one base URI declaration.
    pub const XQST0032: &str = "XQST0032";
    /// It is a static error if a module contains multiple bindings for the same namespace prefix.
    pub const XQST0033: &str = "XQST0033";
    /// It is a static error if multiple functions declared or imported by a module have the same number of arguments and their expanded QNames are equal (as defined by the eq operator).
    pub const XQST0034: &str = "XQST0034";
    /// It is a static error if a Prolog contains more than one default collation declaration, or the value specified by a default collation declaration is not present in statically known collations.
    pub const XQST0038: &str = "XQST0038";
    /// It is a static error for a function declaration or an inline function expression to have more than one parameter with the same name.
    pub const XQST0039: &str = "XQST0039";
    /// It is a static error if the attributes specified by a direct element constructor do not have distinct expanded QNames.
    pub const XQST0040: &str = "XQST0040";
    /// It is a static error if the name of a variable annotation, a function annotation, or the function name in a function declaration is in a reserved namespace.
    pub const XQST0045: &str = "XQST0045";
    /// It is a static error if multiple module imports in the same Prolog specify the same target namespace.
    pub const XQST0047: &str = "XQST0047";
    /// It is a static error if a function or variable declared in a library module is not in the target namespace of the library module.
    pub const XQST0048: &str = "XQST0048";
    /// It is a static error if two or more variables declared or imported by a module have equal expanded QNames (as defined by the eq operator.)
    pub const XQST0049: &str = "XQST0049";
    /// The type named in a cast or castable expression must be the name of a type defined in the in-scope schema types, and the type must be simple.
    pub const XQST0052: &str = "XQST0052";
    /// It is a static error if a Prolog contains more than one copy-namespaces declaration.
    pub const XQST0055: &str = "XQST0055";
    /// It is a static error if a schema import binds a namespace prefix but does not specify a target namespace other than a zero-length string.
    pub const XQST0057: &str = "XQST0057";
    /// It is a static error if multiple schema imports specify the same target namespace.
    pub const XQST0058: &str = "XQST0058";
    /// It is a static error if an implementation is unable to process a schema or module import by finding a schema or module with the specified target namespace.
    pub const XQST0059: &str = "XQST0059";
    /// It is a static error if the name of a function in a function declaration is not in a namespace (expanded QName has a null namespace URI).
    pub const XQST0060: &str = "XQST0060";
    /// A static error is raised if a Prolog contains more than one ordering mode declaration.
    pub const XQST0065: &str = "XQST0065";
    /// More than one default element/type namespace declaration, or more than one default function namespace declaration, in a prolog.
    pub const XQST0066: &str = "XQST0066";
    /// A static error is raised if a Prolog contains more than one construction declaration.
    pub const XQST0067: &str = "XQST0067";
    /// A static error is raised if a Prolog contains more than one boundary-space declaration.
    pub const XQST0068: &str = "XQST0068";
    /// More than one empty order declaration in a prolog.
    pub const XQST0069: &str = "XQST0069";
    /// A static error is raised if one of the predefined prefixes xml or xmlns appears in a namespace declaration or a default namespace declaration, or if any of the following conditions is statically detected in any expression or declaration: The prefix xml is bound to some namespace URI other than http://www.w3.org/XML/1998/namespace. A prefix other than xml is bound to the namespace URI http://www.w3.org/XML/1998/namespace. The prefix xmlns is bound to any namespace URI. A prefix other than xmlns is bound to the namespace URI http://www.w3.org/2000/xmlns/.
    pub const XQST0070: &str = "XQST0070";
    /// A static error is raised if the namespace declaration attributes of a direct element constructor do not have distinct names.
    pub const XQST0071: &str = "XQST0071";
    /// It is a static error if a collation subclause in an order by clause of a FLWOR expression does not identify a collation that is present in statically known collations.
    pub const XQST0076: &str = "XQST0076";
    /// It is a static error if an extension expression contains neither a pragma that is recognized by the implementation nor an expression enclosed in curly braces.
    pub const XQST0079: &str = "XQST0079";
    /// It is a static error if the namespace URI in a namespace declaration attribute is a zero-length string, and the implementation does not support [XML Names 1.1].
    pub const XQST0085: &str = "XQST0085";
    /// It is a static error if the encoding specified in a Version Declaration does not conform to the definition of EncName specified in [XML 1.0].
    pub const XQST0087: &str = "XQST0087";
    /// It is a static error if the literal that specifies the target namespace in a module import or a module declaration is of zero length.
    pub const XQST0088: &str = "XQST0088";
    /// It is a static error if a variable bound in a for or window clause of a FLWOR expression, and its associated positional variable, do not have distinct names (expanded QNames).
    pub const XQST0089: &str = "XQST0089";
    /// It is a static error if a character reference does not identify a valid character in the version of XML that is in use.
    pub const XQST0090: &str = "XQST0090";
    /// The name of each grouping variable must be equal (by the eq operator on expanded QNames) to the name of a variable in the input tuple stream.
    pub const XQST0094: &str = "XQST0094";
    /// It is a static error for a decimal-format to specify a value that is not valid for a given property, as described in statically known decimal formats
    pub const XQST0097: &str = "XQST0097";
    /// It is a static error if, for any named or unnamed decimal format, the properties representing characters used in a picture string do not each have distinct values. The following properties represent characters used in a picture string: decimal-separator, exponent-separator, grouping-separator, percent, per-mille, the family of ten decimal digits starting with zero-digit, digit, and pattern-separator.
    pub const XQST0098: &str = "XQST0098";
    /// No module may contain more than one ContextItemDecl.
    pub const XQST0099: &str = "XQST0099";
    /// All variables in a window clause must have distinct names.
    pub const XQST0103: &str = "XQST0103";
    /// A TypeName that is specified in a validate expression must be found in the in-scope schema definitions
    pub const XQST0104: &str = "XQST0104";
    /// It is a static error if a function declaration contains both a %private and a %public annotation.
    pub const XQST0106: &str = "XQST0106";
    /// It is a static error if an output declaration occurs in a library module.
    pub const XQST0108: &str = "XQST0108";
    /// It is a static error if the local name of an output declaration in the http://www.w3.org/2010/xslt-xquery-serialization namespace is not one of the serialization parameter names listed in C.1 Static Context Components, or if the name of an output declaration is use-character-maps .
    pub const XQST0109: &str = "XQST0109";
    /// It is a static error if the same serialization parameter is used more than once in an output declaration.
    pub const XQST0110: &str = "XQST0110";
    /// It is a static error for a query prolog to contain two decimal formats with the same name, or to contain two default decimal formats.
    pub const XQST0111: &str = "XQST0111";
    /// Specifying a VarValue or VarDefaultValue for a context item declaration in a library module is a static error.
    pub const XQST0113: &str = "XQST0113";
    /// It is a static error for a decimal format declaration to define the same property more than once.
    pub const XQST0114: &str = "XQST0114";
    /// It is a static error if the document specified by the option "http://www.w3.org/2010/xslt-xquery-serialization":parameter-document raises a serialization error.
    pub const XQST0115: &str = "XQST0115";
    /// It is a static error if a variable declaration contains both a %private and a %public annotation, more than one %private annotation, or more than one %public annotation.
    pub const XQST0116: &str = "XQST0116";
    /// In a direct element constructor, the name used in the end tag must exactly match the name used in the corresponding start tag, including its prefix or absence of a prefix.
    pub const XQST0118: &str = "XQST0118";
    /// It is a static error if the implementation is not able to process the value of an output:parameter-document declaration to produce an XDM instance.
    pub const XQST0119: &str = "XQST0119";
    /// It is a static error if an inline function expression is annotated as %public or %private.
    pub const XQST0125: &str = "XQST0125";
    /// The namespace axis is not supported.
    pub const XQST0134: &str = "XQST0134";
    /// It is a static error if a named item type declaration is recursive, unless it satisfies the conditions defined in 3.2.8.3.1 Recursive Record Types.
    pub const XQST0140: &str = "XQST0140";
    /// It is a static error if two or more item types declared or imported by a module have equal expanded QNames (as defined by the eq operator.)
    pub const XQST0146: &str = "XQST0146";
    /// It is a static error if an optional parameter in a function declaration is followed by a parameter that does not have a default value.
    pub const XQST0148: &str = "XQST0148";
    /// It is a static error if the name following extends in a labeled record declaration does not identify a labeled record type, if a labeled record type extends itself, directly or indirectly, or if the declared type of a redeclared fixed field is not a subtype of the declared type of the inherited field.
    pub const XQST0155: &str = "XQST0155";
    /// It is a type error if the content sequence in an element constructor contains an attribute node following a node that is not an attribute node.
    pub const XQTY0024: &str = "XQTY0024";
    /// It is a type error if the argument of a validate expression does not evaluate to exactly one document or element node.
    pub const XQTY0030: &str = "XQTY0030";
    /// It is a type error if the typed value of a copied element or attribute node is namespace-sensitive when construction mode is preserve and copy-namespaces mode is no-preserve.
    pub const XQTY0086: &str = "XQTY0086";
    /// It is a type error if the content sequence in an element constructor contains a function.
    pub const XQTY0105: &str = "XQTY0105";
    /// The expression of a finally clause must return an empty sequence (XQuery 4.0).
    pub const XQTY0153: &str = "XQTY0153";
    /// Dynamic error (unclassified).
    pub const XTDE0000: &str = "XTDE0000";
    /// The effective value of an attribute value template is not one of the permitted values for that attribute.
    pub const XTDE0030: &str = "XTDE0030";
    /// The stylesheet invocation's initial-template name does not match any named template, or names one that is not public or final.
    pub const XTDE0040: &str = "XTDE0040";
    /// The initial function is not a public function with that arity.
    pub const XTDE0041: &str = "XTDE0041";
    /// The invocation names an initial mode but supplies no initial match selection.
    pub const XTDE0044: &str = "XTDE0044";
    /// The stylesheet invocation's initial mode is not eligible as an initial mode (not public or final).
    pub const XTDE0045: &str = "XTDE0045";
    /// A visible stylesheet parameter that is explicitly or implicitly mandatory has no value supplied when the stylesheet is primed; for a static parameter, prior to the static analysis phase.
    pub const XTDE0050: &str = "XTDE0050";
    /// Sequence constructor produced a node where one is not allowed.
    pub const XTDE0410: &str = "XTDE0410";
    /// Attribute or namespace node created after a child.
    pub const XTDE0420: &str = "XTDE0420";
    /// A namespace node conflicts with one already on the element.
    pub const XTDE0430: &str = "XTDE0430";
    /// A namespace node with no name (a default namespace) on an element in no namespace.
    pub const XTDE0440: &str = "XTDE0440";
    /// A map (or other non-node item) cannot be added to the content of a node.
    pub const XTDE0450: &str = "XTDE0450";
    /// xsl:mode on-multiple-match="fail" and more than one template rule of equal import precedence and priority matched.
    pub const XTDE0540: &str = "XTDE0540";
    /// xsl:mode on-no-match="fail" and no template matched.
    pub const XTDE0555: &str = "XTDE0555";
    /// xsl:next-match used where there is no current template rule.
    pub const XTDE0560: &str = "XTDE0560";
    /// fn:apply-templates selects a mode that is not explicitly declared in the containing package, or accepted from a used package, or whose visibility is private (XSLT 4.0).
    pub const XTDE0565: &str = "XTDE0565";
    /// A global variable, key or function definition is circular.
    pub const XTDE0640: &str = "XTDE0640";
    /// A required parameter was not supplied.
    pub const XTDE0700: &str = "XTDE0700";
    /// A computed element name is not a lexical QName.
    pub const XTDE0820: &str = "XTDE0820";
    /// A computed element name uses a prefix that is not bound.
    pub const XTDE0830: &str = "XTDE0830";
    /// xsl:element's namespace attribute is not an xs:anyURI, or is the xmlns namespace URI.
    pub const XTDE0835: &str = "XTDE0835";
    /// A computed attribute name is not a lexical QName.
    pub const XTDE0850: &str = "XTDE0850";
    /// xsl:attribute with no namespace attribute: the effective value of the name attribute is the string xmlns.
    pub const XTDE0855: &str = "XTDE0855";
    /// A computed attribute name uses a prefix that is not bound.
    pub const XTDE0860: &str = "XTDE0860";
    /// xsl:attribute's namespace attribute is not an xs:anyURI, or is the xmlns namespace URI.
    pub const XTDE0865: &str = "XTDE0865";
    /// xsl:processing-instruction: the name is not both an NCName and a PITarget (not `xml' in any case).
    pub const XTDE0890: &str = "XTDE0890";
    /// xsl:namespace: the string value is the reserved xmlns namespace URI (the anyURI-lexical half of the rule is vacuous under XSD 1.1).
    pub const XTDE0905: &str = "XTDE0905";
    /// xsl:namespace: the name is neither a zero-length string nor an NCName, or is "xmlns".
    pub const XTDE0920: &str = "XTDE0920";
    /// xsl:namespace: the "xml" prefix and the XML namespace URI must be bound to each other, not to anything else.
    pub const XTDE0925: &str = "XTDE0925";
    /// xsl:namespace: the URI evaluates to a zero-length string.
    pub const XTDE0930: &str = "XTDE0930";
    /// xsl:number: an item in the value attribute's atomized result cannot convert to a non-negative integer.
    pub const XTDE0980: &str = "XTDE0980";
    /// A pair of sort key values cannot be ordered: the XPath lt operator raises an error for them (XSLT 3.0 §13.1.2).
    pub const XTDE1030: &str = "XTDE1030";
    /// The collation attribute of xsl:sort is not a URI the processor recognises as referring to a collation.
    pub const XTDE1035: &str = "XTDE1035";
    /// The current-group function is used when the current group is absent, or in the course of evaluating a pattern.
    pub const XTDE1061: &str = "XTDE1061";
    /// The current-grouping-key function is used when the current grouping key is absent, or in the course of evaluating a pattern.
    pub const XTDE1071: &str = "XTDE1071";
    /// It is a dynamic error if the collation URI specified to xsl:for-each-group (after resolving against the base URI) is a collation that is not recognized by the implementation.
    pub const XTDE1110: &str = "XTDE1110";
    /// The effective value of xsl:analyze-string/@regex does not conform to the regular-expression syntax.
    pub const XTDE1140: &str = "XTDE1140";
    /// The effective value of xsl:analyze-string/@flags is invalid.
    pub const XTDE1145: &str = "XTDE1145";
    /// fn:document: a fragment identifier the processor does not recognise for the media type, or one selecting something other than nodes.
    pub const XTDE1160: &str = "XTDE1160";
    /// When a URI reference is a relative reference, it is a dynamic error if no base URI is available to resolve the relative reference.
    pub const XTDE1162: &str = "XTDE1162";
    /// No xsl:key declaration with the requested name is in scope.
    pub const XTDE1260: &str = "XTDE1260";
    /// fn:map-for-key names a key that uses a collation other than the Unicode Codepoint Collation, or is defined with composite=yes (spec:xslt-40#func-map-for-key “fn:map-for-key”).
    pub const XTDE1262: &str = "XTDE1262";
    /// fn:key with no context node, or over a tree whose root is not a document node.
    pub const XTDE1270: &str = "XTDE1270";
    /// No decimal-format with the requested name is in scope.
    pub const XTDE1280: &str = "XTDE1280";
    /// A format-number picture string does not conform to F&O's sub-picture rules, evaluated within an XSLT stylesheet.
    pub const XTDE1310: &str = "XTDE1310";
    /// fn:current is evaluated when the context item is absent (as in a stylesheet function's body).
    pub const XTDE1360: &str = "XTDE1360";
    /// fn:unparsed-entity-uri: $node, or the context item when it is omitted, is in a tree whose root is not a document node.
    pub const XTDE1370: &str = "XTDE1370";
    /// fn:unparsed-entity-public-id: $node, or the context item when it is omitted, is in a tree whose root is not a document node.
    pub const XTDE1380: &str = "XTDE1380";
    /// fn:system-property argument is not a QName, or its prefix is not in scope.
    pub const XTDE1390: &str = "XTDE1390";
    /// fn:function-available argument is not a QName, or its prefix is not in scope.
    pub const XTDE1400: &str = "XTDE1400";
    /// It is a dynamic error to evaluate an extension function call under XSLT 1.0 backwards-compatible behavior when no implementation of the extension function is available.
    pub const XTDE1425: &str = "XTDE1425";
    /// fn:type-available argument is not a QName, or its prefix is not in scope.
    pub const XTDE1428: &str = "XTDE1428";
    /// fn:element-available argument is not a QName, or its prefix is not in scope.
    pub const XTDE1440: &str = "XTDE1440";
    /// An extension instruction is not available and has no xsl:fallback.
    pub const XTDE1450: &str = "XTDE1450";
    /// The format attribute of xsl:result-document is not a valid EQName, or names no output definition in the containing package.
    pub const XTDE1460: &str = "XTDE1460";
    /// xsl:result-document evaluated in temporary output state.
    pub const XTDE1480: &str = "XTDE1480";
    /// Two result documents written to the same URI.
    pub const XTDE1490: &str = "XTDE1490";
    /// A resource both read and written in one transformation, by the same absolute URI.
    pub const XTDE1500: &str = "XTDE1500";
    /// Corresponding xsl:merge-key elements of two merge sources differ in the effective value, or the presence, of lang, order, collation, case-order or data-type.
    pub const XTDE2210: &str = "XTDE2210";
    /// An input sequence to xsl:merge is not sorted by its merge keys and sort-before-merge is not yes.
    pub const XTDE2220: &str = "XTDE2220";
    /// An invocation of an abstract component was evaluated; no package supplied an implementation.
    pub const XTDE3052: &str = "XTDE3052";
    /// xsl:global-context-item specifies use="required" and no global context item was supplied.
    pub const XTDE3086: &str = "XTDE3086";
    /// xsl:evaluate: the dynamic XPath expression fails to parse or has a static error.
    pub const XTDE3160: &str = "XTDE3160";
    /// xsl:evaluate is disabled in this configuration.
    pub const XTDE3175: &str = "XTDE3175";
    /// fn:accumulator-before/after names an undeclared accumulator.
    pub const XTDE3340: &str = "XTDE3340";
    /// The accumulator has no value at this node (or is not applicable).
    pub const XTDE3350: &str = "XTDE3350";
    /// fn:accumulator-before/after called on a node of a tree to which the accumulator is not applicable — the initial match selection's tree under an initial mode whose xsl:mode does not name it in use-accumulators.
    pub const XTDE3362: &str = "XTDE3362";
    /// xsl:map: two entries with the same key.
    pub const XTDE3365: &str = "XTDE3365";
    /// An accumulator's value depends on itself.
    pub const XTDE3400: &str = "XTDE3400";
    /// The current-merge-group function is used when the current merge group is absent.
    pub const XTDE3480: &str = "XTDE3480";
    /// The $source argument of current-merge-group matches the name of no xsl:merge-source of the current merge operation.
    pub const XTDE3490: &str = "XTDE3490";
    /// The current-merge-key function is used when the current merge key is absent.
    pub const XTDE3510: &str = "XTDE3510";
    /// xsl:try cannot recover the state of a final result tree because rollback-output="no" disabled recovery.
    pub const XTDE3530: &str = "XTDE3530";
    /// xsl:message terminate="yes" was reached.
    pub const XTMM9000: &str = "XTMM9000";
    /// xsl:assert: the test attribute evaluates to false.
    pub const XTMM9001: &str = "XTMM9001";
    /// An element or attribute is not permitted where it appears.
    pub const XTSE0010: &str = "XTSE0010";
    /// An attribute value is outside its declared lexical space.
    pub const XTSE0020: &str = "XTSE0020";
    /// A stylesheet declares a construct in a reserved namespace (xsl, fn, xs, xsi, math, map, array, err, xml).
    pub const XTSE0080: &str = "XTSE0080";
    /// Static error to use a reserved namespace in the name of any extension function or extension instruction, other than a function or instruction defined in this specification or in a normatively referenced specification. It is a static error to use a prefix bound to a reserved namespace in the [xsl:]extension-element-prefixes attribute.
    pub const XTSE0085: &str = "XTSE0085";
    /// An attribute is not permitted on this element.
    pub const XTSE0090: &str = "XTSE0090";
    /// The version attribute of a stylesheet module's root is not a valid xs:decimal.
    pub const XTSE0110: &str = "XTSE0110";
    /// An xsl:stylesheet, xsl:transform, or xsl:package element must not have any text node children. (This rule applies after stripping of whitespace text nodes as described in 4.3 Stripping Whitespace from the Stylesheet.)
    pub const XTSE0120: &str = "XTSE0120";
    /// A token of the fixed-namespaces attribute has no permitted form, locates no namespace well-formed XML document as a URI, or binds xmlns, or binds xml and the XML namespace other than to each other (XSLT 4.0).
    pub const XTSE0122: &str = "XTSE0122";
    /// It is a static error if the value of an [xsl:]default-collation attribute, after resolving against the base URI, contains no URI that the implementation recognizes as a collation URI.
    pub const XTSE0125: &str = "XTSE0125";
    /// An xsl:stylesheet, xsl:transform or xsl:package element has a child element whose name has a null namespace URI.
    pub const XTSE0130: &str = "XTSE0130";
    /// Stylesheet root element is not xsl:stylesheet or xsl:transform.
    pub const XTSE0150: &str = "XTSE0150";
    /// Cannot retrieve the included or imported stylesheet module.
    pub const XTSE0165: &str = "XTSE0165";
    /// An xsl:include element is not a top-level element.
    pub const XTSE0170: &str = "XTSE0170";
    /// A stylesheet module directly or indirectly includes itself.
    pub const XTSE0180: &str = "XTSE0180";
    /// An xsl:import element is not a top-level element.
    pub const XTSE0190: &str = "XTSE0190";
    /// A stylesheet module directly or indirectly imports itself.
    pub const XTSE0210: &str = "XTSE0210";
    /// xsl:import-schema contains an xs:schema element and has a schema-location attribute, or a namespace attribute conflicting with the contained schema's target namespace.
    pub const XTSE0215: &str = "XTSE0215";
    /// An imported schema document cannot be retrieved or is not a valid schema.
    pub const XTSE0220: &str = "XTSE0220";
    /// An XSLT element that is required to be empty has content other than comments or processing instructions.
    pub const XTSE0260: &str = "XTSE0260";
    /// One stylesheet module in a package specifies input-type-annotations="strip" and another specifies "preserve" (XSLT 3.0 §4.4.1).
    pub const XTSE0265: &str = "XTSE0265";
    /// The same NameTest appears in both an xsl:strip-space and an xsl:preserve-space declaration of the same import precedence.
    pub const XTSE0270: &str = "XTSE0270";
    /// A prefixed lexical QName used as an attribute value (or within an XPath expression) in the stylesheet has a prefix with no in-scope namespace declaration.
    pub const XTSE0280: &str = "XTSE0280";
    /// An XSLT pattern is not in the pattern grammar.
    pub const XTSE0340: &str = "XTSE0340";
    /// Unescaped left curly bracket in a fixed part of an attribute value template.
    pub const XTSE0350: &str = "XTSE0350";
    /// Unescaped right curly bracket in a fixed part of an attribute value template.
    pub const XTSE0370: &str = "XTSE0370";
    /// An xsl:template has neither match nor name; or mode/priority without match; or visibility without name.
    pub const XTSE0500: &str = "XTSE0500";
    /// xsl:template/@priority is not a valid xs:decimal.
    pub const XTSE0530: &str = "XTSE0530";
    /// Two xsl:mode declarations of one mode at the same import precedence give conflicting explicit values for an attribute.
    pub const XTSE0545: &str = "XTSE0545";
    /// xsl:template/@mode: empty list, repeated token, invalid token, or #all with others.
    pub const XTSE0550: &str = "XTSE0550";
    /// Two sibling xsl:param elements have name attributes representing the same expanded QName.
    pub const XTSE0580: &str = "XTSE0580";
    /// A variable-binding element (xsl:variable, xsl:param, xsl:with-param) has both select and non-empty content.
    pub const XTSE0620: &str = "XTSE0620";
    /// A package contains more than one non-hidden binding of a global variable with the same name and the same import precedence, and none with that name at a higher precedence.
    pub const XTSE0630: &str = "XTSE0630";
    /// xsl:call-template/@name does not match any named template.
    pub const XTSE0650: &str = "XTSE0650";
    /// A package contains more than one template with the same name and the same import precedence, and none with that name at a higher precedence.
    pub const XTSE0660: &str = "XTSE0660";
    /// Two sibling xsl:with-param elements have name attributes representing the same expanded QName.
    pub const XTSE0670: &str = "XTSE0670";
    /// xsl:call-template passes a non-tunnel parameter the called template does not declare as a non-tunnel parameter (not under XSLT 1.0 behavior).
    pub const XTSE0680: &str = "XTSE0680";
    /// xsl:call-template does not supply a value for a required non-tunnel parameter.
    pub const XTSE0690: &str = "XTSE0690";
    /// A use-attribute-sets reference names an undefined xsl:attribute-set.
    pub const XTSE0710: &str = "XTSE0710";
    /// An attribute set is dependent on itself.
    pub const XTSE0720: &str = "XTSE0720";
    /// An xsl:attribute-set with streamable="yes" references, in use-attribute-sets, a set that does not specify streamable="yes".
    pub const XTSE0730: &str = "XTSE0730";
    /// A stylesheet function's name is not in a namespace.
    pub const XTSE0740: &str = "XTSE0740";
    /// An xsl:param of an xsl:function has a select attribute or content; a function's parameters take their values from the call.
    pub const XTSE0760: &str = "XTSE0760";
    /// An xsl:param child of an xsl:function specifies required="no" while a following-sibling xsl:param does not (XSLT 4.0: optional parameters come last).
    pub const XTSE0761: &str = "XTSE0761";
    /// Two xsl:function declarations have the same name and arity at the same import precedence, with no declaration of higher precedence.
    pub const XTSE0770: &str = "XTSE0770";
    /// Static error if an attribute on a literal result element is in the XSLT namespace, unless it is one of the attributes explicitly defined in this specification.
    pub const XTSE0805: &str = "XTSE0805";
    /// Static error if a namespace prefix is used within the [xsl:]exclude-result-prefixes attribute and there is no namespace binding in scope for that prefix.
    pub const XTSE0808: &str = "XTSE0808";
    /// Static error if the value #default is used within the [xsl:]exclude-result-prefixes attribute and the parent element of the [xsl:]exclude-result-prefixes attribute has no default namespace.
    pub const XTSE0809: &str = "XTSE0809";
    /// Two xsl:namespace-alias declarations share a literal namespace URI and import precedence but disagree on the target.
    pub const XTSE0810: &str = "XTSE0810";
    /// xsl:namespace-alias prefix has no in-scope declaration.
    pub const XTSE0812: &str = "XTSE0812";
    /// Static error if the select attribute of the xsl:attribute element is present unless the element has empty content.
    pub const XTSE0840: &str = "XTSE0840";
    /// Static error if the select attribute of the xsl:value-of element is present when the content of the element is non-empty.
    pub const XTSE0870: &str = "XTSE0870";
    /// Static error if the select attribute of the xsl:processing-instruction element is present unless the element has empty content.
    pub const XTSE0880: &str = "XTSE0880";
    /// xsl:namespace has select together with non-fallback content, or neither select nor content.
    pub const XTSE0910: &str = "XTSE0910";
    /// Static error if the select attribute of the xsl:comment element is present unless the element has empty content.
    pub const XTSE0940: &str = "XTSE0940";
    /// Static error if the value attribute of xsl:number is present unless the select, level, count, and from attributes are all absent.
    pub const XTSE0975: &str = "XTSE0975";
    /// An xsl:sort element with a select attribute has non-empty content.
    pub const XTSE1015: &str = "XTSE1015";
    /// Static error if an xsl:sort element other than the first in a sequence of sibling xsl:sort elements has a stable attribute.
    pub const XTSE1017: &str = "XTSE1017";
    /// An xsl:perform-sort instruction with a select attribute has content other than xsl:sort and xsl:fallback.
    pub const XTSE1040: &str = "XTSE1040";
    /// Static error if the current-group function is used within a pattern.
    pub const XTSE1060: &str = "XTSE1060";
    /// Static error if the current-grouping-key function is used within a pattern.
    pub const XTSE1070: &str = "XTSE1070";
    /// xsl:for-each-group needs exactly one grouping attribute.
    pub const XTSE1080: &str = "XTSE1080";
    /// It is a static error to specify the collation attribute or the composite attribute if neither the group-by attribute nor group-adjacent attribute is specified.
    pub const XTSE1090: &str = "XTSE1090";
    /// Static error if the xsl:analyze-string instruction contains neither an xsl:matching-substring nor an xsl:non-matching-substring element.
    pub const XTSE1130: &str = "XTSE1130";
    /// xsl:key requires exactly one of `use` or non-empty content.
    pub const XTSE1205: &str = "XTSE1205";
    /// It is a static error if the xsl:key declaration has a collation attribute whose value (after resolving against the base URI) is not a URI recognized by the implementation as referring to a collation.
    pub const XTSE1210: &str = "XTSE1210";
    /// It is a static error if there are several xsl:key declarations in the same package with the same key name and different effective collations.
    pub const XTSE1220: &str = "XTSE1220";
    /// Static error if there are several xsl:key declarations in a package with the same key name and different effective values for the composite attribute.
    pub const XTSE1222: &str = "XTSE1222";
    /// Static error if a named or unnamed decimal format contains two conflicting values for the same attribute in different xsl:decimal-format declarations having the same import precedence, unless there is another definition of the same attribute with higher import precedence.
    pub const XTSE1290: &str = "XTSE1290";
    /// Static error if the character specified in the zero-digit attribute is not a digit or is a digit that does not have the numeric value zero.
    pub const XTSE1295: &str = "XTSE1295";
    /// Static error if, for any named or unnamed decimal format, the variables representing characters used in a picture string do not each have distinct values. These variables are decimal-separator-sign, grouping-sign, percent-sign, per-mille-sign, digit-zero-sign, digit-sign, and pattern-separator-sign.
    pub const XTSE1300: &str = "XTSE1300";
    /// Static error if there is no namespace bound to the prefix on the element bearing the [xsl:]extension-element-prefixes attribute or, when #default is specified, if there is no default namespace.
    pub const XTSE1430: &str = "XTSE1430";
    /// An instruction (xsl:source-document, xsl:element, xsl:attribute, xsl:copy, xsl:copy-of, or a literal result element) has both a `type` and a `validation` attribute.
    pub const XTSE1505: &str = "XTSE1505";
    /// The type attribute of xsl:element/attribute/copy/copy-of/document (or xsl:type on a literal result element) is not a valid, resolvable type name.
    pub const XTSE1520: &str = "XTSE1520";
    /// xsl:attribute's type attribute refers to a complex type definition.
    pub const XTSE1530: &str = "XTSE1530";
    /// Static error if two xsl:output declarations within an output definition specify explicit values for the same attribute (other than cdata-section-elements, suppress-indentation, and use-character-maps), with the values of the attributes being not equal, unless there is another xsl:output declaration within the same output definition that has higher import precedence and that specifies an explicit value for the same attribute.
    pub const XTSE1560: &str = "XTSE1560";
    /// xsl:output's method is no valid EQName, or an unprefixed one names no Serialization 3.1 method.
    pub const XTSE1570: &str = "XTSE1570";
    /// Two or more xsl:character-map declarations with the same name and the same import precedence, and none higher.
    pub const XTSE1580: &str = "XTSE1580";
    /// A use-character-maps name on xsl:output or xsl:character-map matches no xsl:character-map in the containing package.
    pub const XTSE1590: &str = "XTSE1590";
    /// An xsl:character-map references itself, directly or indirectly, through use-character-maps.
    pub const XTSE1600: &str = "XTSE1600";
    /// xsl:import-schema in a processor that is not schema-aware.
    pub const XTSE1650: &str = "XTSE1650";
    /// xsl:element requires a name attribute.
    pub const XTSE1660: &str = "XTSE1660";
    /// Two xsl:merge-source children of one xsl:merge have different numbers of xsl:merge-key children.
    pub const XTSE2200: &str = "XTSE2200";
    /// xsl:use-package names a package that is not available at the requested version.
    pub const XTSE3000: &str = "XTSE3000";
    /// An xsl:use-package appears in a stylesheet module not at the stylesheet level of the package's principal module.
    pub const XTSE3008: &str = "XTSE3008";
    /// A component's explicit exposed visibility (xsl:expose naming it) is inconsistent with its declared visibility.
    pub const XTSE3010: &str = "XTSE3010";
    /// A non-wildcard token in xsl:expose/@names matches no component in the containing package.
    pub const XTSE3020: &str = "XTSE3020";
    /// xsl:expose with component="*" has a `names` attribute that is not a wildcard.
    pub const XTSE3022: &str = "XTSE3022";
    /// An xsl:expose declaration would make a component abstract when it is not declared abstract.
    pub const XTSE3025: &str = "XTSE3025";
    /// A non-wildcard token in xsl:accept/@names matches no component in the used package.
    pub const XTSE3030: &str = "XTSE3030";
    /// The component attribute of xsl:accept specifies * (all component kinds) and the names attribute is not a wildcard.
    pub const XTSE3032: &str = "XTSE3032";
    /// The visibility an xsl:accept assigns is incompatible with the component's visibility in the used package.
    pub const XTSE3040: &str = "XTSE3040";
    /// Two or more homonymous components are accepted into one package with a visibility other than hidden.
    pub const XTSE3050: &str = "XTSE3050";
    /// A non-wildcard token in xsl:accept/@names matches a component declared in an xsl:override child of the same xsl:use-package.
    pub const XTSE3051: &str = "XTSE3051";
    /// A component declaration in xsl:override is homonymous with another declaration of the using package, regardless of import precedence.
    pub const XTSE3055: &str = "XTSE3055";
    /// An xsl:override child is not homonymous with any component of the used package.
    pub const XTSE3058: &str = "XTSE3058";
    /// The component an xsl:override declaration refers to has a visibility other than public or abstract.
    pub const XTSE3060: &str = "XTSE3060";
    /// The signature of an overriding component is not compatible with the component it overrides.
    pub const XTSE3070: &str = "XTSE3070";
    /// A top-level package (as distinct from a library package) contains a component whose visibility is abstract.
    pub const XTSE3080: &str = "XTSE3080";
    /// An xsl:package with declared-modes="yes" refers to a mode (explicitly, or the unnamed mode implicitly) that it neither declares with xsl:mode nor accepts from a used package.
    pub const XTSE3085: &str = "XTSE3085";
    /// More than one xsl:global-context-item declaration within one stylesheet module, or inconsistent declarations across modules.
    pub const XTSE3087: &str = "XTSE3087";
    /// xsl:context-item has both an `as` attribute and use="absent".
    pub const XTSE3088: &str = "XTSE3088";
    /// xsl:global-context-item has both an `as` attribute and use="absent".
    pub const XTSE3089: &str = "XTSE3089";
    /// A template rule in a mode declared typed="strict" has a match pattern whose leading element-axis EQName names no global element declaration in the in-scope schema components.
    pub const XTSE3105: &str = "XTSE3105";
    /// xsl:break/xsl:next-iteration appears outside tail position in an xsl:iterate body.
    pub const XTSE3120: &str = "XTSE3120";
    /// xsl:break/xsl:on-completion cannot have both select and body.
    pub const XTSE3125: &str = "XTSE3125";
    /// An xsl:with-param of xsl:next-iteration names no xsl:param of the innermost containing xsl:iterate.
    pub const XTSE3130: &str = "XTSE3130";
    /// Static error if the select attribute of the xsl:try element is present and the element has children other than xsl:catch and xsl:fallback elements.
    pub const XTSE3140: &str = "XTSE3140";
    /// Static error if the select attribute of the xsl:catch element is present unless the element has empty content.
    pub const XTSE3150: &str = "XTSE3150";
    /// An xsl:function with no xsl:param children has a streamability attribute with a value other than unclassified.
    pub const XTSE3155: &str = "XTSE3155";
    /// xsl:sequence, xsl:on-empty or xsl:on-non-empty has both a select attribute and a sequence constructor.
    pub const XTSE3185: &str = "XTSE3185";
    /// Two sibling xsl:merge-source elements have the same name.
    pub const XTSE3190: &str = "XTSE3190";
    /// An xsl:merge-source combines for-each-item with for-each-source, use-accumulators or streamable, or has use-accumulators without for-each-source.
    pub const XTSE3195: &str = "XTSE3195";
    /// An xsl:merge-key element with a select attribute has non-empty content.
    pub const XTSE3200: &str = "XTSE3200";
    /// xsl:map-entry has both a select attribute and content.
    pub const XTSE3280: &str = "XTSE3280";
    /// A use-accumulators list contains an invalid token, a duplicate, #all beside another value, or a name that is not a declared-streamable accumulator visible in the package.
    pub const XTSE3300: &str = "XTSE3300";
    /// A package contains two or more non-hidden accumulators with the same expanded QName and the same import precedence, and none at a higher precedence.
    pub const XTSE3350: &str = "XTSE3350";
    /// An xsl:accumulator-rule specifies capture="yes" without phase="end" (spec:xslt-40#capturing-accumulators “Capturing Accumulators”).
    pub const XTSE3355: &str = "XTSE3355";
    /// A package contains a construct declared streamable that is not guaranteed-streamable by the streamability analysis.
    pub const XTSE3430: &str = "XTSE3430";
    /// A template rule inside xsl:override names #all or the unnamed mode (explicitly, via #default, or by omitting mode=).
    pub const XTSE3440: &str = "XTSE3440";
    /// Static error if a variable declared with static="yes" is inconsistent with another static variable of the same name that is declared earlier in stylesheet tree order and that has lower import precedence.
    pub const XTSE3450: &str = "XTSE3450";
    /// xsl:apply-imports in a template rule declared within xsl:override.
    pub const XTSE3460: &str = "XTSE3460";
    /// The current-merge-group function is used within a pattern.
    pub const XTSE3470: &str = "XTSE3470";
    /// The current-merge-key function is used within a pattern.
    pub const XTSE3500: &str = "XTSE3500";
    /// A parameter to xsl:iterate is implicitly mandatory.
    pub const XTSE3520: &str = "XTSE3520";
    /// An xsl:mode declaration with one or more xsl:template children has no name attribute (XSLT 4.0 enclosing modes).
    pub const XTSE4005: &str = "XTSE4005";
    /// An xsl:mode declaration has a child xsl:template with a name attribute, with a mode attribute, or with no match attribute (XSLT 4.0).
    pub const XTSE4010: &str = "XTSE4010";
    /// An enclosing xsl:mode, or one of its child xsl:template elements, has a default-mode attribute differing from the mode's name (XSLT 4.0).
    pub const XTSE4015: &str = "XTSE4015";
    /// A package contains an enclosing xsl:mode and an xsl:template outside it that references that mode in its mode attribute (XSLT 4.0).
    pub const XTSE4020: &str = "XTSE4020";
    /// A package contains an enclosing xsl:mode and a second xsl:mode with the same name and the same import precedence (XSLT 4.0).
    pub const XTSE4025: &str = "XTSE4025";
    /// A package contains two xsl:item-type or xsl:record-type declarations having the same name and the same import precedence (XSLT 4.0).
    pub const XTSE4030: &str = "XTSE4030";
    /// An item type named N contains in its as attribute a reference to N, or to an item type that references N directly or indirectly (XSLT 4.0).
    pub const XTSE4035: &str = "XTSE4035";
    /// A template rule has an as attribute S and is applicable to a mode declared with an as attribute T, and S is not a subtype of T (XSLT 4.0).
    pub const XTSE4040: &str = "XTSE4040";
    /// The value of an [xsl:]schema-role in a stylesheet package does not match the value of the role attribute on some xsl:import-schema element in the same package (XSLT 4.0).
    pub const XTSE4045: &str = "XTSE4045";
    /// The result of evaluating an xsl:template's sequence constructor does not match the template's declared `as` type. XSLT 3.0 §6.1: "It is a type error if the result of evaluating the sequence constructor cannot be converted to the required type". Declared, NOT yet raised — xsl:template/@as performs no conversion at all in this engine (measured 2026-08-30 against Saxon, 3 cells NO-ERROR vs XTTE0505; chipped as task_6f2620af, a different judgment from the code-assignment arc that found it).
    pub const XTTE0505: &str = "XTTE0505";
    /// xsl:apply-templates with no select attribute evaluated when the context item is not a node.
    pub const XTTE0510: &str = "XTTE0510";
    /// Value does not match the declared `as` type.
    pub const XTTE0570: &str = "XTTE0570";
    /// Conversion of a supplied parameter value to its required type fails; also reused when a supplied context item does not match xsl:context-item / xsl:global-context-item's declared type.
    pub const XTTE0590: &str = "XTTE0590";
    /// A parameter's DEFAULT value does not match its declared `as` type. NOT AN XSLT 3.0 CODE — a plain substring search over specs/xslt-rec30.xml finds nothing; it is XSLT 2.0's: "If a default value is given explicitly, that is, if there is either a select attribute or a non-empty sequence constructor, then it is a type error if the default value cannot be converted to the required type, using the function conversion rules". Adopted for 3.0 too on three agreeing warrants — XSLT30TS pins it (tests/misc/error/error-0600a.xsl), Saxon raises it for a 3.0 stylesheet and is internally consistent (with-param -> XTTE0590, param default -> XTTE0600), and XTTE0590's own wording is "the SUPPLIED value of a parameter", which a default is not. Raised via COERCE-DEFAULT-PARAM-FOR-AS.
    pub const XTTE0600: &str = "XTTE0600";
    /// The result of an xsl:function does not match the function's declared `as` type. XSLT 3.0 assigns this code to the FUNCTION RESULT specifically, where XTTE0570 is the VARIABLE's: "If the as attribute [of xsl:function] is specified, then the result evaluated by the sequence constructor ... is converted to the required type, using the function conversion rules. It is a type error if this conversion fails". RAISED since 2026-08-30: APPLY-USER-XSL-FUNCTION binds *AS-CONVERSION-CODE* to it around the shared COERCE-PARAM-VALUE-FOR-AS, arbitrated against Saxon-HE 12.9 (3 cells, all three failure modes).
    pub const XTTE0780: &str = "XTTE0780";
    /// xsl:copy with no `select` evaluated when the context item is absent.
    pub const XTTE0945: &str = "XTTE0945";
    /// xsl:copy or xsl:copy-of with validation="preserve" copies a node with namespace-sensitive content (a typed value holding xs:QName or xs:NOTATION) under copy-namespaces="no", or such an attribute without its parent element.
    pub const XTTE0950: &str = "XTTE0950";
    /// xsl:number with no value or select attribute is evaluated when the context item is not a node.
    pub const XTTE0990: &str = "XTTE0990";
    /// xsl:number: the result of evaluating the select attribute is anything other than a single node.
    pub const XTTE1000: &str = "XTTE1000";
    /// xsl:sort: a sort key value is a sequence of more than one item (XSLT 3.0 §13.1.3; XSLT 1.0 behaviour would take the first).
    pub const XTTE1020: &str = "XTTE1020";
    /// group-adjacent did not yield exactly one grouping key.
    pub const XTTE1100: &str = "XTTE1100";
    /// group-starting-with/group-ending-with population is not nodes.
    pub const XTTE1120: &str = "XTTE1120";
    /// validation=strict: schema validity assessment found the constructed node invalid.
    pub const XTTE1510: &str = "XTTE1510";
    /// validation=strict: no matching top-level declaration in the schema.
    pub const XTTE1512: &str = "XTTE1512";
    /// validation=lax: schema validity assessment found the constructed node invalid.
    pub const XTTE1515: &str = "XTTE1515";
    /// xsl:copy or xsl:copy-of's type attribute refers to a complex type definition and an item being copied is an attribute node.
    pub const XTTE1535: &str = "XTTE1535";
    /// type= names a type the constructed element/attribute fails schema validity assessment against.
    pub const XTTE1540: &str = "XTTE1540";
    /// A constructed attribute cannot be validated against a type derived from xs:QName or xs:NOTATION.
    pub const XTTE1545: &str = "XTTE1545";
    /// A validated document node's children are not exactly one element, no text, and any comments and processing instructions.
    pub const XTTE1550: &str = "XTTE1550";
    /// When validating a document node, document-level constraints (such as ID/IDREF constraints) are not satisfied.
    pub const XTTE1555: &str = "XTTE1555";
    /// An item selected by a merge key in one input sequence is not comparable using the XPath le operator with one selected by the corresponding key in another.
    pub const XTTE2230: &str = "XTTE2230";
    /// A required context item (xsl:context-item use="required") was not supplied to a template invoked by name.
    pub const XTTE3090: &str = "XTTE3090";
    /// xsl:apply-templates in a mode declared typed="yes", "strict" or "lax" selected an element or attribute whose type annotation is xs:untyped or xs:untypedAtomic.
    pub const XTTE3100: &str = "XTTE3100";
    /// xsl:apply-templates in a mode declared typed="no" selected an element or attribute whose type annotation is anything other than xs:untyped or xs:untypedAtomic.
    pub const XTTE3110: &str = "XTTE3110";
    /// xsl:evaluate: the with-params expression is not a single map of type map(xs:QName, item()*).
    pub const XTTE3165: &str = "XTTE3165";
    /// xsl:evaluate: the namespace-context expression is not a single node.
    pub const XTTE3170: &str = "XTTE3170";
    /// xsl:copy/@select selected more than one item.
    pub const XTTE3180: &str = "XTTE3180";
    /// xsl:evaluate: the result does not match the `as` type.
    pub const XTTE3210: &str = "XTTE3210";
    /// fn:accumulator-before/after called when the context item is not a node, or is an attribute/namespace node.
    pub const XTTE3360: &str = "XTTE3360";
    /// xsl:map content is not a sequence of maps, or a map-entry key is not one atomic value.
    pub const XTTE3375: &str = "XTTE3375";
    /// An xsl:array instruction with a for-each attribute includes JNode items mixed (in the same array member) with non-JNode items (XSLT 4.0).
    pub const XTTE4060: &str = "XTTE4060";
    /// In a replace expression where value of is not specified, it is a dynamic error if the node returned by the target expression does not have a parent.
    pub const XUDY0009: &str = "XUDY0009";
    /// In a copy modify expression, it is a dynamic error if the modify clause modifies any node that was not created by the copy clause.
    pub const XUDY0014: &str = "XUDY0014";
    /// It is a dynamic error if any node is the target of more than one rename expression within the same query.
    pub const XUDY0015: &str = "XUDY0015";
    /// It is a dynamic error if any node is the target of more than one replace expression (without value of being specified) within the same query.
    pub const XUDY0016: &str = "XUDY0016";
    /// It is a dynamic error if any node is the target of more than one replace value of expression within the same query.
    pub const XUDY0017: &str = "XUDY0017";
    /// It is a dynamic error if the XDM instance that would result from applying all the updates in a query violates any constraint specified in [XQuery and XPath Data Model (XDM) 3.0]. In this case, none of the updates in the query are made effective.
    pub const XUDY0021: &str = "XUDY0021";
    /// It is a dynamic error if an insert, replace, or rename expression affects an element node by introducing a new namespace binding that conflicts with one of its existing namespace bindings.
    pub const XUDY0023: &str = "XUDY0023";
    /// It is a dynamic error if the effect of a set of updating expressions is to introduce conflicting namespace bindings into an element node.
    pub const XUDY0024: &str = "XUDY0024";
    /// It is a dynamic error if the target expression of an insert, replace, or rename expression evaluates to an empty sequence.
    pub const XUDY0027: &str = "XUDY0027";
    /// In an insert expression where before or after is specified, it is a dynamic error if the node returned by the target expression does not have a parent.
    pub const XUDY0029: &str = "XUDY0029";
    /// It is a dynamic error if an insert expression specifies the insertion of an attribute node before or after a child of a document node.
    pub const XUDY0030: &str = "XUDY0030";
    /// It is a dynamic error if multiple calls to fn:put in the same snapshot specify the same URI (after resolution of relative URIs).
    pub const XUDY0031: &str = "XUDY0031";
    /// It is a dynamic error if the pending update list returned by the modify expression of a CopyModifyExpr or TransformWithExpr contains a upd:put update primitive.
    pub const XUDY0037: &str = "XUDY0037";
    /// It is a dynamic error if the function returned by the PrimaryExpr of a dynamic function invocation is an updating function, and the dynamic function invocation is not a partial function application.
    pub const XUDY0038: &str = "XUDY0038";
    /// It is a static error if an updating expression is used where the expression category rules prohibit it.
    pub const XUST0001: &str = "XUST0001";
    /// It is a static error if a Prolog contains more than one revalidation declaration.
    pub const XUST0003: &str = "XUST0003";
    /// It is a static error if a revalidation declaration in a Prolog specifies a revalidation mode that is not supported by the current implementation.
    pub const XUST0026: &str = "XUST0026";
    /// It is a static error if an %updating or %simple annotation is used on a VarDecl.
    pub const XUST0032: &str = "XUST0032";
    /// It is a static error to use more than one %updating or %simple annotation in a given annotation set.
    pub const XUST0033: &str = "XUST0033";
    /// It is a type error if the insertion sequence of an insert expression contains an attribute node following a node that is not an attribute node.
    pub const XUTY0004: &str = "XUTY0004";
    /// In an insert expression where into, as first into, or as last into is specified, it is a type error if the target expression returns a non-empty result that does not consist of a single element or document node.
    pub const XUTY0005: &str = "XUTY0005";
    /// In an insert expression where before or after is specified, it is a type error if the target expression returns a non-empty result that does not consist of a single element, text, comment, or processing instruction node.
    pub const XUTY0006: &str = "XUTY0006";
    /// It is a type error if the target expression of a delete expression does not return a sequence of zero or more nodes.
    pub const XUTY0007: &str = "XUTY0007";
    /// In a replace expression, it is a type error if the target expression returns a non-empty result that does not consist of a single element, attribute, text, comment, or processing instruction node.
    pub const XUTY0008: &str = "XUTY0008";
    /// In a replace expression where value of is not specified and the target is an element, text, comment, or processing instruction node, it is a type error if the replacement sequence does not consist of zero or more element, text, comment, or processing instruction nodes.
    pub const XUTY0010: &str = "XUTY0010";
    /// In a replace expression where value of is not specified and the target is an attribute node, it is a type error if the replacement sequence does not consist of zero or more attribute nodes.
    pub const XUTY0011: &str = "XUTY0011";
    /// In a rename expression, it is a type error if the target expression returns a non-empty result that does not consist of a single element, attribute, or processing instruction node.
    pub const XUTY0012: &str = "XUTY0012";
    /// In a copy modify expression, it is a type error if a source expression in the copy clause does not return a single node.
    pub const XUTY0013: &str = "XUTY0013";
    /// It is a type error if an insert expression specifies the insertion of an attribute node into a document node.
    pub const XUTY0022: &str = "XUTY0022";
}
