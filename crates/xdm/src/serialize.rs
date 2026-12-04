//! The XML output method, first slice (Serialization 3.1 §8).
//!
//! What the first stylesheets need: the declaration (or its omission),
//! elements with their attributes and the namespace declarations they
//! carry or need, text and attribute escaping, comments and processing
//! instructions, empty elements as `<a/>`. Indentation, character maps,
//! CDATA sections, the HTML/XHTML/text/JSON methods and encodings
//! beyond UTF-8 come with the parameters the Lisp serializer already
//! declares (`+output-spec-attribute-accessors+`), emitted rather than
//! rewritten.

use std::fmt::Write as _;

use crate::pending::Pending;
use crate::tree::{Node, NodeKind, NodeRef};

/// The output method (Serialization 3.1 §5–§9). Four of the six so far:
/// the XML method; the XHTML method, which serializes as XML with the
/// HTML compatibility rules of §6; the HTML method; the text method.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    Xml,
    Xhtml,
    /// Serialization 3.1 §7. Not XML: no declaration, void elements with
    /// no slash, boolean attributes minimized, script and style content
    /// unescaped.
    Html,
    /// Serialization 3.1 §9: the string value of the result — every text
    /// node, in document order, with NO escaping and no XML declaration;
    /// elements, attributes, comments and processing instructions leave
    /// nothing but their text.
    Text,
}

#[derive(Clone, Copy, Debug)]
pub struct SerializationParams {
    pub omit_xml_declaration: bool,
    /// `indent="yes"`: whitespace between the children of an element that
    /// has no text child, two spaces per level — the engine's
    /// INDENT-RESULT-TREE and *INDENT-WIDTH* (Saxon uses three; both are
    /// conformant, and the ratchet compares against the engine).
    pub indent: bool,
    pub method: Method,
    /// `escape-uri-attributes` (Serialization 3.1 §6.1.13), default yes:
    /// the xhtml method percent-encodes the non-ASCII characters of a
    /// URI attribute value. `no` leaves the value alone, which is what
    /// output-0103 asks for.
    pub escape_uri_attributes: bool,
    /// `standalone` (Serialization 3.1 §5.1.6): written in the XML
    /// declaration when present, omitted when None.
    pub standalone: Option<bool>,
    /// `include-content-type` (§6.1.14 / §7.4.13), default yes: the html
    /// families add a Content-Type meta to a recognized `head`.
    pub include_content_type: bool,
    /// `media-type` (§7.4.13): the content type that meta states. None
    /// is the method's own default, text/html.
    pub media_type: Option<&'static str>,
    /// `undeclare-prefixes` (§5.1.8): XML 1.1 only. This serializer
    /// writes version 1.0, where prefix undeclaration is not possible,
    /// so `yes` is the error SEPM0010 — raised by the caller, which is
    /// where the engine raises it too (SERIALIZE-RESULT).
    pub undeclare_prefixes: bool,
    /// `version` (§5.1.2): the XML declaration's version, None 1.0. Under
    /// 1.1 with undeclare-prefixes a prefix undeclaration (`xmlns:p=""`)
    /// is written; otherwise it is not.
    pub version: Option<&'static str>,
    /// `cdata-section-elements` (§5.1.5): (namespace URI, local name) of
    /// the elements whose text children are written as CDATA sections.
    pub cdata_section_elements: &'static [(&'static str, &'static str)],
    /// `suppress-indentation` (§5.1.4): (namespace URI, local name) of the
    /// elements inside which no whitespace is added, as for a formatted
    /// element.
    pub suppress_indentation: &'static [(&'static str, &'static str)],
    /// `use-character-maps` (§11): each character of a text node or an
    /// attribute value written as its string, unescaped.
    pub character_map: &'static [(char, &'static str)],
    /// `html-version` (§6, §7.1): 5.0 selects the HTML5 void elements and,
    /// under xhtml, recognizes HTML5's no-namespace elements.
    pub html_version: Option<f64>,
    /// The html method's URI attributes escaped as libxslt escapes them
    /// (cl plan-0628: the browser profile's; libxml2's htmlAttrDumpOutput)
    /// in place of Serialization 3.1 §7.4.12's non-ASCII-only rule: href,
    /// action and src, and name on an a element, an element and attribute
    /// in no namespace, any case; the value's leading blanks dropped and
    /// every octet but an unreserved character and `@/:=?;#%&,+'
    /// percent-encoded, `&', `<' and `>' written as references first. Off
    /// by default.
    pub libxslt_uri_attributes: bool,
}

impl SerializationParams {
    /// The serializer's defaults, as a constant: what a stylesheet that sets
    /// nothing gets. Generated modules write `SerializationParams { <the
    /// fields their xsl:output sets>, ..SerializationParams::DEFAULT }` in a
    /// `const`, where `Default::default()` cannot be called (E0015); a field
    /// added here then reaches every generated module with its default
    /// (cl plan-0041 S3; plan-0043 S1).
    pub const DEFAULT: SerializationParams = SerializationParams {
        omit_xml_declaration: false,
        indent: false,
        method: Method::Xml,
        escape_uri_attributes: true,
        standalone: None,
        include_content_type: true,
        media_type: None,
        undeclare_prefixes: false,
        version: None,
        cdata_section_elements: &[],
        suppress_indentation: &[],
        character_map: &[],
        html_version: None,
        libxslt_uri_attributes: false,
    };
}

// `..SerializationParams::DEFAULT' in a generated `const' compiles on stable
// Rust only while the struct has no drop glue: a const cannot run a
// destructor (E0493, rust-lang/rust#133214), and struct update drops the
// base temporary. So every field is 'static and Copy — the owned values
// (version, the QName lists, the character map) interned, one leak per
// distinct value, as media_type always was — and a field that needs a
// destructor fails HERE, at the kernel, not in every generated module
// (plan-0043 S1).
const _: () = assert!(
    !std::mem::needs_drop::<SerializationParams>(),
    "SerializationParams must not need drop: generated OUTPUT constants write ..SerializationParams::DEFAULT"
);

/// S as a 'static string, one leak per distinct value (a stylesheet or a
/// query has few).
pub fn intern_str(s: &str) -> &'static str {
    use std::sync::Mutex;
    static SEEN: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());
    let mut seen = SEEN.lock().expect("the interned strings");
    if let Some(x) = seen.iter().find(|x| **x == s) {
        return x;
    }
    let x: &'static str = Box::leak(s.to_string().into_boxed_str());
    seen.push(x);
    x
}

/// A (namespace URI, local name) list as a 'static slice, one leak per
/// distinct list: cdata-section-elements, suppress-indentation.
pub fn intern_names(names: &[(String, String)]) -> &'static [(&'static str, &'static str)] {
    use std::sync::Mutex;
    static SEEN: Mutex<Vec<&'static [(&'static str, &'static str)]>> = Mutex::new(Vec::new());
    if names.is_empty() {
        return &[];
    }
    let mut seen = SEEN.lock().expect("the interned name lists");
    if let Some(x) = seen.iter().find(|x| x.len() == names.len() && x.iter().zip(names).all(|(a, b)| a.0 == b.0 && a.1 == b.1)) {
        return x;
    }
    let x: &'static [(&'static str, &'static str)] =
        Box::leak(names.iter().map(|(u, l)| (intern_str(u), intern_str(l))).collect::<Vec<_>>().into_boxed_slice());
    seen.push(x);
    x
}

/// A character map as a 'static slice, one leak per distinct map.
pub fn intern_char_map(map: &[(char, String)]) -> &'static [(char, &'static str)] {
    use std::sync::Mutex;
    static SEEN: Mutex<Vec<&'static [(char, &'static str)]>> = Mutex::new(Vec::new());
    if map.is_empty() {
        return &[];
    }
    let mut seen = SEEN.lock().expect("the interned character maps");
    if let Some(x) = seen.iter().find(|x| x.len() == map.len() && x.iter().zip(map).all(|(a, b)| a.0 == b.0 && a.1 == b.1)) {
        return x;
    }
    let x: &'static [(char, &'static str)] = Box::leak(map.iter().map(|(c, s)| (*c, intern_str(s))).collect::<Vec<_>>().into_boxed_slice());
    seen.push(x);
    x
}

impl Default for SerializationParams {
    fn default() -> Self {
        SerializationParams::DEFAULT
    }
}

/// Serialization 3.1 §6, verbatim: an element is "recognized as an HTML
/// element by the XHTML output method if the element node is in the
/// XHTML namespace, regardless of the value of the html-version
/// serialization parameter or if the html-version serialization
/// parameter is absent; or the value of the html-version serialization
/// parameter is 5.0, the element has a null namespace URI, and the local
/// part of the name is equal to the name of an element defined by
/// HTML5". Without html-version 5.0 only the first clause can hold: a
/// no-namespace `br` is NOT an HTML element and closes `<br></br>`, which
/// is what the engine and SaxonJ-HE 13.0 both write; with it, the second
/// does too (plan-0034 S2: QT3 Serialization-xhtml-2, `<br/>`).
const XHTML_NS: &str = "http://www.w3.org/1999/xhtml";

/// The elements HTML5 defines (the W3C HTML5 REC's §4 index, with the
/// obsolete-but-defined keygen), for §6's second clause.
const HTML5_ELEMENTS: &[&str] = &[
    "a", "abbr", "address", "area", "article", "aside", "audio", "b", "base", "bdi", "bdo", "blockquote", "body", "br",
    "button", "canvas", "caption", "cite", "code", "col", "colgroup", "data", "datalist", "dd", "del", "details", "dfn",
    "dialog", "div", "dl", "dt", "em", "embed", "fieldset", "figcaption", "figure", "footer", "form", "h1", "h2", "h3",
    "h4", "h5", "h6", "head", "header", "hgroup", "hr", "html", "i", "iframe", "img", "input", "ins", "kbd", "keygen",
    "label", "legend", "li", "link", "main", "map", "mark", "menu", "meta", "meter", "nav", "noscript", "object", "ol",
    "optgroup", "option", "output", "p", "param", "picture", "pre", "progress", "q", "rb", "rp", "rt", "rtc", "ruby",
    "s", "samp", "script", "section", "select", "small", "source", "span", "strong", "style", "sub", "summary", "sup",
    "table", "tbody", "td", "template", "textarea", "tfoot", "th", "thead", "time", "title", "tr", "track", "u", "ul",
    "var", "video", "wbr",
];

/// Serialization 3.1 §6, verbatim: "The following XHTML elements have an
/// EMPTY content model: area, base, br, col, embed, hr, img, input,
/// link, meta, basefont, frame, isindex, and param." NOT the HTML5 void
/// list, which this engine uses only when html-version is 5.0: it lacks
/// basefont, frame and isindex and adds keygen, source, track and wbr.
const HTML_VOID: &[&str] = &[
    "area", "base", "br", "col", "embed", "hr", "img", "input", "keygen", "link", "meta", "param",
    "source", "track", "wbr",
];

const EMPTY_CONTENT_MODEL: &[&str] = &[
    "area", "base", "basefont", "br", "col", "embed", "frame", "hr", "img", "input", "isindex",
    "link", "meta", "param",
];

/// Serialization 3.1 §6.1.4: no whitespace may be added or removed
/// beside an inline element. The engine's *HTML-INLINE-ELEMENT-NAMES*,
/// the union of the XHTML 1.0 DTDs' %inline with HTML5's phrasing
/// elements, matched by LOCAL NAME whatever the namespace: adding no
/// whitespace is always within §6.1.4's MAY, so a wider table can only
/// indent less.
const INLINE: &[&str] = &[
    "a", "abbr", "acronym", "applet", "b", "basefont", "bdo", "big", "br", "button", "cite",
    "code", "dfn", "em", "font", "i", "iframe", "img", "input", "kbd", "label", "map", "object",
    "q", "s", "samp", "script", "select", "small", "span", "strike", "strong", "sub", "sup",
    "textarea", "tt", "u", "var", "ins", "del", "audio", "bdi", "canvas", "data", "datalist",
    "embed", "mark", "meter", "output", "picture", "progress", "ruby", "time", "video", "wbr",
];

/// Serialization 3.1 §6.1.4: "the formatted elements being those
/// recognized as HTML elements with local names pre, script, style,
/// title, and textarea" — no whitespace is added inside one, nor inside
/// its descendants.
const FORMATTED: &[&str] = &["pre", "script", "style", "title", "textarea"];

/// Serialization 3.1 §6.1.13 / §7.4.12: the HTML attributes whose values
/// are URIs — HTML 4.01's %URI-typed attributes plus HTML5's formaction,
/// manifest and poster (the engine's *HTML-URI-ATTRIBUTE-NAMES*). Matched
/// by attribute name alone, whatever the element, which is what the
/// engine does.
const URI_ATTRIBUTES: &[&str] = &[
    "action", "archive", "background", "cite", "classid", "codebase", "data", "formaction",
    "href", "longdesc", "manifest", "poster", "profile", "src", "usemap",
];

/// Is attribute ATTR of element ELEMENT (both in no namespace) one whose
/// value libxslt URI-escapes in html output (htmlAttrDumpOutput)?
fn libxslt_uri_attribute(element: &str, attr: &str) -> bool {
    ["href", "action", "src"].iter().any(|a| attr.eq_ignore_ascii_case(a)) || (attr.eq_ignore_ascii_case("name") && element.eq_ignore_ascii_case("a"))
}

/// A URI attribute's value as libxslt writes it: `&', `<' and `>' as
/// references (xmlNodeListGetString's encoding), the leading blanks
/// dropped, then xmlURIEscapeStr's escaping with `@/:=?;#%&,+' kept — what
/// it writes is the attribute's text, quoted and nothing more.
fn libxslt_uri_escape(s: &str) -> String {
    let encoded = s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    let mut out = String::with_capacity(encoded.len());
    for b in encoded.trim_start_matches([' ', '\t', '\n', '\r']).bytes() {
        if b.is_ascii_alphanumeric() || b"-_.!~*'()@/:=?;#%&,+".contains(&b) {
            out.push(b as char);
        } else {
            let _ = write!(out, "%{:02X}", b);
        }
    }
    out
}

/// Percent-encode every non-ASCII octet of a URI attribute value, the
/// value first put in Normalization Form C.
fn uri_escape(s: &str) -> String {
    // HTML 4.01 B.2.1's recipe, which the catalogue's expected results
    // follow: the value is put in Normalization Form C FIRST, so a
    // decomposed `å' escapes to %C3%A5 rather than a%CC%8A
    // (output-0101, six ratchet DIFFs on the day the html method
    // opened).
    let s = crate::unicode::nfc(s);
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b < 128 {
            out.push(b as char);
        } else {
            let _ = write!(out, "%{:02X}", b);
        }
    }
    out
}

/// Serialization 3.1 §7.3: the elements whose CONTENT the HTML output
/// method must not escape. A browser reads `if (a &lt; b)` literally, so
/// escaping here does not merely look wrong — it ships broken JavaScript
/// and CSS. HTML ONLY: the xhtml method serializes as XML and escapes.
const RAW_TEXT: &[&str] = &["script", "style"];

/// Serialization 3.1 §7.2's minimized form: `checked="checked"` is
/// written `checked`. Keyed by (ELEMENT, ATTRIBUTE) — the engine's
/// *HTML-BOOLEAN-ATTRIBUTES*, every row of which was probed against
/// Saxon, because an attribute-only rule minimizes `div checked` and
/// `input defer` as well, and a pair wrongly in the table DESTROYS the
/// value. Missing a pair only makes the output verbose.
const BOOLEAN_ATTRIBUTES: &[(&str, &[&str])] = &[
    ("area", &["nohref"]),
    ("audio", &["autoplay", "controls", "loop", "muted"]),
    ("button", &["autofocus", "disabled", "formnovalidate"]),
    ("details", &["open"]),
    ("dialog", &["open"]),
    ("dir", &["compact"]),
    ("dl", &["compact"]),
    ("fieldset", &["disabled"]),
    ("form", &["novalidate"]),
    ("frame", &["noresize"]),
    ("hr", &["noshade"]),
    ("iframe", &["seamless"]),
    ("img", &["ismap"]),
    ("input", &["autofocus", "checked", "disabled", "formnovalidate", "multiple", "readonly", "required"]),
    ("menu", &["compact"]),
    ("object", &["declare"]),
    ("ol", &["compact", "reversed"]),
    ("optgroup", &["disabled"]),
    ("option", &["disabled", "selected"]),
    ("script", &["async", "defer"]),
    ("select", &["disabled", "multiple", "required"]),
    ("style", &["scoped"]),
    ("td", &["nowrap"]),
    ("textarea", &["autofocus", "disabled", "readonly", "required"]),
    ("th", &["nowrap"]),
    ("track", &["default"]),
    ("ul", &["compact"]),
    ("video", &["autoplay", "controls", "loop", "muted"]),
];

/// Minimized on ANY element (the engine's *HTML-BOOLEAN-GLOBAL-ATTRIBUTES*).
const BOOLEAN_GLOBAL_ATTRIBUTES: &[&str] = &["hidden"];

/// Whether (ELEMENT, ATTRIBUTE) with this VALUE takes the minimized
/// form. The value MUST equal the attribute name, case-insensitively:
/// `checked="CHECKED"` minimizes, `checked="true"` and `checked=""` do
/// not.
fn boolean_attribute(element: &str, attribute: &str, value: &str) -> bool {
    if !ascii_ci_eq(value, attribute) {
        return false;
    }
    in_table(BOOLEAN_GLOBAL_ATTRIBUTES, attribute)
        || BOOLEAN_ATTRIBUTES
            .iter()
            .any(|(e, attrs)| ascii_ci_eq(e, element) && in_table(attrs, attribute))
}

fn ascii_ci_eq(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b)
}

fn in_table(table: &[&str], local: &str) -> bool {
    table.iter().any(|n| ascii_ci_eq(n, local))
}

/// Serialize NODE (a document or element) with the XML method.
pub fn serialize_xml(node: &Node, params: &SerializationParams) -> String {
    serialize_xml_in(node, params, &mut Late { metered: false, refused: None })
}

/// [`serialize_xml`] as fn:serialize runs it (cl plan-0469, decision
/// 752): each node written reads the deadline, in the name of the builtin
/// running, and a refusal stops the writing and is answered.
pub fn serialize_xml_checked(node: &Node, params: &SerializationParams) -> crate::error::XdmResult<String> {
    let mut late = Late { metered: true, refused: None };
    let out = serialize_xml_in(node, params, &mut late);
    match late.refused {
        Some(e) => Err(e),
        None => Ok(out),
    }
}

/// Whether a serialization reads the deadline, and its refusal once one
/// has stopped it.
struct Late {
    metered: bool,
    refused: Option<crate::error::XdmError>,
}

impl Late {
    /// One node more: false once the deadline has refused the writing.
    fn go_on(&mut self) -> bool {
        if !self.metered {
            return true;
        }
        if self.refused.is_none() {
            if let Err(e) = crate::metered::due_running(1, "fn:serialize") {
                self.refused = Some(e);
            }
        }
        self.refused.is_none()
    }
}

fn serialize_xml_in(node: &Node, params: &SerializationParams, late: &mut Late) -> String {
    if params.method == Method::Text {
        return text_mapped(node.string_value(), params);
    }
    let mut out = String::new();
    declaration(params, &mut out);
    let mut scope = Scope::new();
    write_node(node.doc.node_ref(node.index), &mut out, &mut scope, params.indent, 0, params, late);
    out
}

/// The XML declaration. Serialization 3.1 §7.4.2: the HTML output method
/// writes none, whatever omit-xml-declaration says. (The document type
/// declaration is the caller's: xpath-ir's serfn writes it, with
/// doctype-system and doctype-public, before the first element — plan-0034
/// S2.)
fn declaration(params: &SerializationParams, out: &mut String) {
    if params.omit_xml_declaration || matches!(params.method, Method::Html | Method::Text) {
        return;
    }
    let _ = write!(out, "<?xml version=\"{}\" encoding=\"UTF-8\"", params.version.unwrap_or("1.0"));
    // §5.1.1: standalone, when the parameter names one.
    match params.standalone {
        Some(true) => out.push_str(" standalone=\"yes\""),
        Some(false) => out.push_str(" standalone=\"no\""),
        None => {}
    }
    out.push_str("?>");
    // Indented output puts the document element on its own line; the
    // unindented form runs the declaration straight into it (measured
    // against the engine, 2026-09-20).
    if params.indent {
        out.push('\n');
    }
}

/// The declarations of each open element with content, innermost last,
/// and which of them declare anything: a prefix is looked up in those
/// alone, so an element nested N deep under no declaration is not N frames'
/// search (cl plan-0637: a million nested elements took 120 s).
struct Scope {
    frames: Vec<Vec<(String, String)>>,
    bound: Pending<usize>,
}

impl Scope {
    fn new() -> Scope {
        let mut s = Scope { frames: vec![vec![("xml".into(), "http://www.w3.org/XML/1998/namespace".into())]], bound: Pending::new() };
        s.bound.push(0);
        s
    }

    fn push(&mut self, frame: Vec<(String, String)>) {
        if !frame.is_empty() {
            self.bound.push(self.frames.len());
        }
        self.frames.push(frame);
    }

    fn pop(&mut self) {
        self.frames.pop();
        if self.bound.top().is_some_and(|i| *i == self.frames.len()) {
            self.bound.pop();
        }
    }
}

fn in_scope<'a>(scope: &'a Scope, prefix: &str) -> Option<&'a str> {
    for &i in scope.bound.iter_rev() {
        for (p, u) in scope.frames[i].iter().rev() {
            if p == prefix {
                return Some(u.as_str());
            }
        }
    }
    None
}

/// Record that PREFIX must be bound to URI on this element unless the
/// element already declares the prefix or the scope binds it to URI.
fn need_declaration(
    frame: &[(String, String)],
    scope: &Scope,
    needed: &mut Vec<(String, String)>,
    prefix: &str,
    uri: &str,
) {
    let declared_here = frame.iter().any(|(p, _)| p == prefix);
    if !declared_here && in_scope(scope, prefix) != Some(uri) && !needed.iter().any(|(p, _)| p == prefix) {
        needed.push((prefix.to_string(), uri.to_string()));
    }
}

/// Indent only ELEMENT-ONLY content: adding whitespace around a text node
/// would change the data. The one rule that makes `indent` safe, and the
/// reason it is a property of the CHILDREN (the engine's %INDENTABLE-P).
fn indentable(children: &[NodeRef<'_>]) -> bool {
    !children.is_empty() && !children.iter().any(|c| c.kind() == NodeKind::Text)
}

/// An element whose start tag is written and whose end tag is not: what its
/// children's writing and its end tag need.
struct Element {
    /// Its name as written.
    name: String,
    /// The children's `indent` (the element's, unless formatted).
    indent: bool,
    depth: usize,
    inside: bool,
    previous_inline: bool,
    inject_meta: bool,
    htmlish: bool,
    raw_text: bool,
    cdata: bool,
}

/// An element whose content is being written, or the document node whose
/// children are: kept on [`write_node`]'s worklist (cl plan-0637).
struct Open<'d> {
    children: Vec<NodeRef<'d>>,
    next: usize,
    /// None the document node's.
    element: Option<Element>,
    indent: bool,
    depth: usize,
}

/// NODE written, depth first: each open element's remaining children wait
/// on a worklist, not the stack (cl plan-0637: the recursion died at
/// 12,419 nested elements natively), each child visited as the recursion
/// visited it — [`write_start`] for the node itself, then for each child the
/// parent's indentation and its raw-text and CDATA rules, then the end tag.
#[inline(never)]
fn write_node(
    node: NodeRef<'_>,
    out: &mut String,
    scope: &mut Scope,
    indent: bool,
    depth: usize,
    params: &SerializationParams,
    late: &mut Late,
) {
    let mut open: Pending<Open<'_>> = Pending::new();
    if let Some(o) = write_start(node, out, scope, indent, depth, params, late, Children::All) {
        open.push(o);
    }
    while let Some(top) = open.top() {
        let Some(child) = top.children.get(top.next).copied() else {
            if let Some(e) = open.pop().expect("the top").element {
                write_end(&e, out, scope);
            }
            continue;
        };
        top.next += 1;
        // A document node is not indented itself; its children are
        // visited at the same depth, so the document element starts
        // in column 0.
        let (indent, depth) = match &mut top.element {
            None => (top.indent, top.depth),
            Some(e) => {
                if !write_before(e, child, out) {
                    continue;
                }
                (e.indent, e.depth + 1)
            }
        };
        if let Some(o) = write_start(child, out, scope, indent, depth, params, late, Children::All) {
            open.push(o);
        }
    }
}

/// What PARENT's content says of its next child: the whitespace before it,
/// and a child it answers for itself — false, nothing more to write: a
/// Content-Type meta it replaced, the text of a raw-text or a CDATA element.
fn write_before(parent: &mut Element, child: NodeRef<'_>, out: &mut String) -> bool {
    if parent.inject_meta && is_content_type_meta(child) {
        return false;
    }
    let child_inline = parent.htmlish
        && child.kind() == NodeKind::Element
        && child
            .name()
            .map(|n| in_table(INLINE, n.local.as_ref()))
            .unwrap_or(false);
    if parent.inside && !child_inline && !parent.previous_inline {
        let _ = write!(out, "\n{}", "  ".repeat(parent.depth + 1));
    }
    parent.previous_inline = child_inline;
    // §7.3: whether a text node is escaped is its
    // PARENT's business, so the parent answers it and the
    // Text arm below stays ignorant.
    if parent.raw_text && child.kind() == NodeKind::Text {
        out.push_str(child.value().unwrap_or(""));
        return false;
    }
    if parent.cdata && child.kind() == NodeKind::Text {
        let _ = write!(out, "<![CDATA[{}]]>", child.value().unwrap_or("").replace("]]>", "]]]]><![CDATA[>"));
        return false;
    }
    true
}

fn write_end(e: &Element, out: &mut String, scope: &mut Scope) {
    if e.inside && !e.previous_inline {
        let _ = write!(out, "\n{}", "  ".repeat(e.depth));
    }
    scope.pop();
    out.push_str("</");
    out.push_str(&e.name);
    out.push('>');
}

/// What is known of the content of an element whose start is written.
#[derive(Clone, Copy, PartialEq)]
enum Children {
    /// The node has them all.
    All,
    /// There are some, and they are not all there yet (a result being made:
    /// [`Writer`], which never indents).
    Coming,
}

/// NODE's own part, before its children: a leaf whole; an element's start
/// tag, its namespace declarations and attributes (and the whole of an
/// empty one), its content then [`Open`] for [`write_node`] to finish; a
/// document node's children likewise.
#[allow(clippy::too_many_arguments)]
fn write_start<'d>(
    node: NodeRef<'d>,
    out: &mut String,
    scope: &mut Scope,
    indent: bool,
    depth: usize,
    params: &SerializationParams,
    late: &mut Late,
    content: Children,
) -> Option<Open<'d>> {
    if !late.go_on() {
        return None;
    }
    match node.kind() {
        NodeKind::Document => {
            return Some(Open { children: node.children().collect(), next: 0, element: None, indent, depth });
        }
        NodeKind::Element => {
            let name = node.name().expect("an element has a name");
            out.push('<');
            out.push_str(&name.lexical());
            // Namespace declarations: those written on the element that
            // the scope does not already bind identically, plus any the
            // element's or its attributes' own names need. Written with
            // the element's own namespace first, then the rest in source
            // order — the engine's observed rule (2026-09-17 differential:
            // three inputs, three orders, one rule), which Serialization
            // 3.1 leaves open.
            let mut frame: Vec<(String, String)> = Vec::new();
            let undeclare = params.undeclare_prefixes && params.version == Some("1.1");
            for (p, u) in node.namespace_declarations() {
                // a prefix undeclaration is XML 1.1's, written only when
                // undeclare-prefixes asks for it (§5.1.8)
                if !p.is_empty() && u.is_empty() && !undeclare {
                    continue;
                }
                if in_scope(scope, p) != Some(u.as_ref()) && !frame.iter().any(|(fp, _)| fp.as_str() == p.as_ref()) {
                    frame.push((p.to_string(), u.to_string()));
                }
            }
            let mut needed: Vec<(String, String)> = Vec::new();
            if let Some(uri) = name.namespace.as_deref() {
                need_declaration(&frame, scope, &mut needed, name.prefix.as_deref().unwrap_or(""), uri);
            } else if in_scope(scope, "").map(|u| !u.is_empty()).unwrap_or(false) && !frame.iter().any(|(p, _)| p.is_empty()) {
                // An unprefixed name in no namespace under a default
                // namespace must undeclare it.
                needed.push((String::new(), String::new()));
            }
            for attr in node.attributes() {
                if let Some(an) = attr.name() {
                    if let (Some(uri), Some(prefix)) = (an.namespace.as_deref(), an.prefix.as_deref()) {
                        need_declaration(&frame, scope, &mut needed, prefix, uri);
                    }
                }
            }
            frame.extend(needed);
            // Stable: the element's own namespace first, the rest in
            // source order.
            // The element's own namespace comes first — and for a name in NO
            // namespace that is the UNDECLARATION, which the engine writes
            // before the element's other declarations (namespace-3158).
            let own_prefix = if name.namespace.is_some() { name.prefix.as_deref().unwrap_or("") } else { "" };
            frame.sort_by_key(|(p, _)| p != own_prefix);
            for (p, u) in &frame {
                if p.is_empty() {
                    let _ = write!(out, " xmlns=\"{}\"", escape_attribute(u));
                } else {
                    let _ = write!(out, " xmlns:{}=\"{}\"", p, escape_attribute(u));
                }
            }
            // The html families' questions about THIS element, all asked
            // of the name and the NAMESPACE (Serialization 3.1 §6 for
            // xhtml, §7.1 for html — where this engine reads the local
            // name alone, as Saxon does). Asked before the attributes,
            // because §7.2's minimized form is keyed by (element,
            // attribute).
            let local = name.local.as_ref();
            let html = params.method == Method::Html;
            let xhtml = params.method == Method::Xhtml;
            let htmlish = html || xhtml;
            let html5 = params.html_version.is_some_and(|v| v >= 5.0);
            let recognized = match params.method {
                Method::Xhtml => name.namespace.as_deref() == Some(XHTML_NS) || (html5 && name.namespace.is_none() && in_table(HTML5_ELEMENTS, local)),
                Method::Html => true,
                Method::Xml | Method::Text => false,
            };
            for attr in node.attributes() {
                let an = attr.name().expect("an attribute has a name");
                let value = attr.value().unwrap_or("");
                // §7.2: `checked="checked"' is written `checked'. HTML
                // only — in XHTML a valueless attribute is not
                // well-formed.
                if html && boolean_attribute(local, an.local.as_ref(), value) {
                    let _ = write!(out, " {}", an.lexical());
                    continue;
                }
                // the browser profile's html method (cl plan-0628): as
                // libxslt writes the value, nothing escaped after
                if html && params.libxslt_uri_attributes && params.escape_uri_attributes && name.namespace.is_none() && an.namespace.is_none() && libxslt_uri_attribute(local, an.local.as_ref()) {
                    let _ = write!(out, " {}=\"{}\"", an.lexical(), libxslt_uri_escape(value));
                    continue;
                }
                // Serialization 3.1 §6.1.13: under the xhtml method with
                // escape-uri-attributes (the default), a URI attribute's
                // non-ASCII characters are percent-encoded — "deliberately
                // confined to non-ASCII characters", so a relative URI
                // stays relative and its ASCII punctuation is untouched.
                let value = if htmlish
                    && params.escape_uri_attributes
                    && in_table(URI_ATTRIBUTES, an.local.as_ref())
                    && !value.is_ascii()
                {
                    uri_escape(value)
                } else {
                    value.to_string()
                };
                // §7.4.? (html): `&' before `{' and `<' are not escaped
                // in an attribute value
                let escaper: fn(&str) -> String = if html { escape_html_attribute } else { escape_attribute };
                let _ = write!(out, " {}=\"{}\"", an.lexical(), mapped(&value, params, escaper));
            }
            let children: Vec<NodeRef<'d>> = if content == Children::All { node.children().collect() } else { Vec::new() };
            // …and the rest of them: expected to be empty (§6 reads the
            // EMPTY-content-model table below html-version 5.0, §7.1 the
            // void list — this engine's requested HTML version is 5.0),
            // formatted (no whitespace inside), raw text (content NOT
            // escaped, html only, §7.3).
            let expected_empty = recognized
                && match params.method {
                    // §6 / §7.1: the void list at html-version 5.0, the
                    // EMPTY content model below it (the html method's
                    // default being 5.0 here)
                    Method::Xhtml if html5 => in_table(HTML_VOID, local),
                    Method::Xhtml => in_table(EMPTY_CONTENT_MODEL, local),
                    Method::Html if params.html_version.is_some_and(|v| v < 5.0) => in_table(EMPTY_CONTENT_MODEL, local),
                    Method::Html => in_table(HTML_VOID, local),
                    Method::Xml | Method::Text => false,
                };
            let named = |list: &[(&str, &str)]| list.iter().any(|(u, l)| *l == local && *u == name.namespace.as_deref().unwrap_or(""));
            let formatted = (htmlish && in_table(FORMATTED, local)) || named(params.suppress_indentation);
            let cdata = named(params.cdata_section_elements);
            let raw_text = html && in_table(RAW_TEXT, local);
            // §6.1.14 / §7.4.13: the Content-Type meta the method adds as
            // the first child of a head it RECOGNIZES — and the author's
            // own Content-Type meta is then discarded. include-content-type
            // is what switches it off.
            let inject_meta =
                recognized && params.include_content_type && ascii_ci_eq(local, "head");
            if content == Children::All && children.is_empty() && !inject_meta {
                if htmlish {
                    if expected_empty {
                        // html: `<br>', no slash at all (§7.1). xhtml:
                        // `<br />', with the space the REC's HTML
                        // compatibility rule requires (§6).
                        out.push_str(if html { ">" } else { " />" });
                    } else {
                        // `<div/>' is read by HTML parsers as an unclosed
                        // start tag, so every other element is expanded
                        out.push('>');
                        out.push_str("</");
                        out.push_str(&name.lexical());
                        out.push('>');
                    }
                } else {
                    out.push_str("/>");
                }
            } else {
                out.push('>');
                scope.push(frame);
                let inside = indent && !formatted && indentable(&children);
                if inject_meta {
                    if inside {
                        let _ = write!(out, "\n{}", "  ".repeat(depth + 1));
                    }
                    let _ = write!(
                        out,
                        "<meta http-equiv=\"Content-Type\" content=\"{}; charset=UTF-8\"{}>",
                        params.media_type.unwrap_or("text/html"),
                        if html { "" } else { " /" }
                    );
                }
                // §6.1.4: whitespace may be added only where it is beside
                // neither this child nor the one before it, if either is
                // an inline element — the per-position rule the engine's
                // %EMIT-ELEMENT-CHILDREN applies, at each child in
                // write_node's loop.
                let element = Element { name: name.lexical(), indent: indent && !formatted, depth, inside, previous_inline: false, inject_meta, htmlish, raw_text, cdata };
                return Some(Open { children, next: 0, element: Some(element), indent, depth });
            }
        }
        NodeKind::Text => {
            // XSLT 3.0 §26.2 (cl plan-0628): the characters whose escaping
            // a stylesheet disabled are written as they are — no escaping,
            // and no character map (Serialization 3.1 §11)
            let text = node.value().unwrap_or("");
            let mut at = 0;
            for (start, end) in node.escaping_disabled() {
                out.push_str(&mapped(&text[at..start], params, escape_text));
                out.push_str(&text[start..end]);
                at = end;
            }
            out.push_str(&mapped(&text[at..], params, escape_text));
        }
        // a namespace node is written as the declaration it is, by the
        // element that carries it; alone it writes nothing
        NodeKind::Namespace => {}
        NodeKind::Comment => {
            out.push_str("<!--");
            out.push_str(node.value().unwrap_or(""));
            out.push_str("-->");
        }
        NodeKind::ProcessingInstruction => {
            out.push_str("<?");
            out.push_str(&node.name().map(|n| n.local.to_string()).unwrap_or_default());
            let data = node.value().unwrap_or("");
            if !data.is_empty() {
                out.push(' ');
                out.push_str(data);
            }
            // §7.1: the html method ends a processing instruction with `>'
            out.push_str(if params.method == Method::Html { ">" } else { "?>" });
        }
        NodeKind::Attribute => {
            // A bare attribute is not serializable as XML (SENR0001 in
            // the full method); the first slice writes its value.
            out.push_str(&escape_text(node.value().unwrap_or("")));
        }
    }
    None
}

/// A result tree serialized while it is being made (cl plan-0699): what a
/// [`crate::builder::Builder`] has finished of it is written here and let go
/// ([`crate::builder::Builder::drain`]), in the bytes [`serialize_xml`] writes
/// of the whole tree — its own writing, given an element's children as they
/// come. Not for `indent', where an element's first child is written by
/// whether a text node is among the ones after it ([`Writer::can`]).
pub struct Writer {
    params: SerializationParams,
    scope: Scope,
    /// The elements whose start tags are written, outermost first.
    open: Vec<Element>,
    out: String,
    /// Written before the first element, given its name: the document type
    /// declaration.
    doctype: Option<Box<dyn FnOnce(&crate::tree::QName) -> Option<String>>>,
}

impl Writer {
    /// Are PARAMS' bytes the same whatever comes after?
    pub fn can(params: &SerializationParams) -> bool {
        !params.indent || params.method == Method::Text
    }

    pub fn new(params: SerializationParams, doctype: Option<Box<dyn FnOnce(&crate::tree::QName) -> Option<String>>>) -> Writer {
        let mut out = String::new();
        declaration(&params, &mut out);
        Writer { params, scope: Scope::new(), open: Vec::new(), out, doctype }
    }

    /// What has been written since the last take.
    pub fn take(&mut self) -> String {
        std::mem::take(&mut self.out)
    }

    /// The elements open: their start tags written.
    pub(crate) fn depth(&self) -> usize {
        self.open.len()
    }

    fn child<'d>(&mut self, node: NodeRef<'d>, content: Children) -> Option<Open<'d>> {
        if self.open.is_empty() && node.kind() == NodeKind::Element {
            if let Some(d) = self.doctype.take().and_then(|f| f(node.name()?)) {
                self.out.push_str(&d);
            }
        }
        let mut late = Late { metered: false, refused: None };
        let depth = self.open.len();
        if let Some(e) = self.open.last_mut() {
            if !write_before(e, node, &mut self.out) {
                return None;
            }
        }
        if content == Children::All {
            write_node(node, &mut self.out, &mut self.scope, false, depth, &self.params, &mut late);
            return None;
        }
        write_start(node, &mut self.out, &mut self.scope, false, depth, &self.params, &mut late, content)
    }

    /// NODE, a finished child of the innermost open element, written whole.
    pub(crate) fn whole(&mut self, node: NodeRef<'_>) {
        if self.params.method == Method::Text {
            if matches!(node.kind(), NodeKind::Element | NodeKind::Text) {
                self.out.push_str(&text_mapped(node.string_value(), &self.params));
            }
            return;
        }
        self.child(node, Children::All);
    }

    /// NODE's start: an element that has content and is still being made.
    pub(crate) fn start(&mut self, node: NodeRef<'_>) {
        let coming = if self.params.method == Method::Text { None } else { self.child(node, Children::Coming).and_then(|o| o.element) };
        // what is not written as an element (the text method's, a meta the
        // method replaced) is open all the same: its place is counted
        self.open.push(coming.unwrap_or_else(|| Element { name: String::new(), indent: false, depth: 0, inside: false, previous_inline: false, inject_meta: false, htmlish: false, raw_text: false, cdata: false }));
    }

    /// The innermost open element's end.
    pub(crate) fn end(&mut self) {
        if let Some(e) = self.open.pop() {
            if !e.name.is_empty() {
                write_end(&e, &mut self.out, &mut self.scope);
            }
        }
    }
}

/// The serializer as one consumer of a builder's drain (cl plan-0730).
impl crate::events::Drain for Writer {
    fn depth(&self) -> usize {
        Writer::depth(self)
    }
    fn whole(&mut self, node: NodeRef<'_>) {
        Writer::whole(self, node)
    }
    fn start(&mut self, node: NodeRef<'_>) {
        Writer::start(self, node)
    }
    fn end(&mut self) {
        Writer::end(self)
    }
}

/// Serialization 3.1 §6.1.14: "any existing meta element child of the
/// head element having an http-equiv attribute with the value
/// Content-Type, making the comparison without regard to case after
/// first stripping leading and trailing spaces from the value of the
/// attribute solely for the purposes of comparison, MUST be discarded".
fn is_content_type_meta(node: NodeRef<'_>) -> bool {
    if node.kind() != NodeKind::Element {
        return false;
    }
    if !node.name().map(|n| ascii_ci_eq(n.local.as_ref(), "meta")).unwrap_or(false) {
        return false;
    }
    node.attributes().any(|a| {
        a.name()
            .map(|n| ascii_ci_eq(n.local.as_ref(), "http-equiv"))
            .unwrap_or(false)
            && ascii_ci_eq(a.value().unwrap_or("").trim(), "Content-Type")
    })
}

/// S escaped by ESCAPE, each character the character map names written as
/// its string instead, unescaped (Serialization 3.1 §11).
/// The text method's S: its characters mapped (Serialization 3.1 §8, §11),
/// nothing escaped.
fn text_mapped(s: String, params: &SerializationParams) -> String {
    if params.character_map.is_empty() { s } else { mapped(&s, params, str::to_string) }
}

fn mapped(s: &str, params: &SerializationParams, escape: fn(&str) -> String) -> String {
    if params.character_map.is_empty() {
        return escape(s);
    }
    let mut out = String::with_capacity(s.len());
    let mut run = String::new();
    for c in s.chars() {
        match params.character_map.iter().find(|(k, _)| *k == c) {
            Some((_, v)) => {
                out.push_str(&escape(&run));
                run.clear();
                out.push_str(v);
            }
            None => run.push(c),
        }
    }
    out.push_str(&escape(&run));
    out
}

pub fn escape_text(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            c if must_reference(c) => {
                let _ = write!(out, "&#{};", c as u32);
            }
            _ => out.push(c),
        }
    }
    out
}

/// Serialization 3.1 §5.1 (the xml method's character expansion): a
/// carriage return, a C0 control other than tab and newline, the C1
/// controls x7F-x9F (NEL among them) and LINE SEPARATOR x2028 are written
/// as character references, so the output re-parses to the same
/// characters (an XML parser normalizes a bare CR, and NEL and LSEP are
/// line ends in XML 1.1). Plan-0034 S2: QT3 K2-Serialization-5..11.
fn must_reference(c: char) -> bool {
    matches!(c, '\r' | '\u{1}'..='\u{8}' | '\u{B}' | '\u{C}' | '\u{E}'..='\u{1F}' | '\u{7F}'..='\u{9F}' | '\u{2028}')
}

/// An attribute value under the html method (Serialization 3.1 §7.1:
/// `The HTML output method MUST NOT escape "<" characters occurring in
/// attribute values', and an `&' immediately followed by `{' is not
/// escaped, as HTML 4.01 B.7.1 asks).
fn escape_html_attribute(s: &str) -> String {
    let e = escape_attribute(s);
    e.replace("&lt;", "<").replace("&amp;{", "&{")
}

pub fn escape_attribute(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\t' => out.push_str("&#9;"),
            '\n' => out.push_str("&#10;"),
            '\r' => out.push_str("&#13;"),
            c if must_reference(c) => {
                let _ = write!(out, "&#{};", c as u32);
            }
            _ => out.push(c),
        }
    }
    out
}
