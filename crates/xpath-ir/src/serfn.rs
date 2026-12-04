//! fn:serialize (F&O 3.1 §14.7.3): the parameters — an
//! output:serialization-parameters element (Serialization 3.1 §3.1, the
//! schema's rules as errors SEPM0017/18/19) or a map (each entry checked
//! against the section's table, XPTY0004) — sequence normalization
//! (Serialization 3.1 §2), and the output methods: xml, xhtml, html and
//! text through the kernel's serializer ([`xdm::serialize`]), json (Serialization 3.1 §9)
//! and adaptive (Serialization 3.1 §10) here.

use crate::ctx::Cx;
use std::rc::Rc;
use xdm::builder::Builder;
use xdm::rt::{Item, Seq};
use xdm::serialize::{serialize_xml_checked, Method, SerializationParams};
use xdm::{AtomicValue, NodeKind, NodeRef, Visit, XdmError, XdmResult};

const SER_NS: &str = "http://www.w3.org/2010/xslt-xquery-serialization";

#[derive(Clone, Copy, PartialEq)]
enum Ty {
    Boolean,
    Str,
    Decimal,
    QNames,
    Method,
    CharMap,
}

/// F&O 3.1 §14.7.3's table: each parameter's type in the map form.
const PARAMS: &[(&str, Ty)] = &[
    ("allow-duplicate-names", Ty::Boolean),
    ("byte-order-mark", Ty::Boolean),
    ("cdata-section-elements", Ty::QNames),
    ("doctype-public", Ty::Str),
    ("doctype-system", Ty::Str),
    ("encoding", Ty::Str),
    ("escape-uri-attributes", Ty::Boolean),
    ("html-version", Ty::Decimal),
    ("include-content-type", Ty::Boolean),
    ("indent", Ty::Boolean),
    ("item-separator", Ty::Str),
    ("json-node-output-method", Ty::Method),
    ("media-type", Ty::Str),
    ("method", Ty::Method),
    ("normalization-form", Ty::Str),
    ("omit-xml-declaration", Ty::Boolean),
    ("standalone", Ty::Boolean),
    ("suppress-indentation", Ty::QNames),
    ("undeclare-prefixes", Ty::Boolean),
    ("use-character-maps", Ty::CharMap),
    ("version", Ty::Str),
];

fn ty(name: &str) -> Option<Ty> {
    PARAMS.iter().find(|(n, _)| *n == name).map(|(_, t)| *t)
}

/// A parameter's value, read from either form.
#[derive(Clone)]
pub enum Val {
    /// None: standalone=omit.
    Bool(Option<bool>),
    Str(String),
    Dec(f64),
    QNames(Vec<(String, String)>),
    CharMap(Vec<(char, String)>),
}

/// The parameters fn:serialize applies, with F&O 3.1's defaults; public
/// since plan-0039 S2, for xsl:output and xsl:result-document.
#[derive(Clone)]
pub struct Params {
    pub method: String,
    pub indent: bool,
    pub omit_xml_declaration: bool,
    pub standalone: Option<bool>,
    pub item_separator: Option<String>,
    pub encoding: Option<String>,
    pub version: Option<String>,
    pub undeclare_prefixes: bool,
    pub cdata: Vec<(String, String)>,
    pub suppress: Vec<(String, String)>,
    pub character_map: Vec<(char, String)>,
    pub html_version: Option<f64>,
    pub json_node_method: String,
    pub allow_duplicate_names: bool,
    pub escape_uri_attributes: bool,
    pub include_content_type: bool,
    pub doctype_public: Option<String>,
    pub doctype_system: Option<String>,
    pub normalization_form: Option<String>,
    /// XSLT's serialization as the engine's SERIALIZE-RESULT writes it
    /// (plan-0039): a newline after the DOCTYPE, and the XML declaration's
    /// encoding as the output definition spells it.
    pub xslt: bool,
    /// byte-order-mark (Serialization 3.1 §5.1.12): a BOM before the output.
    pub byte_order_mark: bool,
    /// media-type (Serialization 3.1 §7.4.9): what an html head's Content-Type meta states.
    pub media_type: Option<String>,
    /// The browser profile's html URI attributes (cl plan-0628): xdm's
    /// SerializationParams::libxslt_uri_attributes. Not a serialization
    /// parameter: route A's transform sets it under the profile.
    pub libxslt_uri_attributes: bool,
}

impl Params {
    /// The parameters VALS name, the rest defaulted; the static errors of
    /// their combination (SEPM0016, SEPM0009, SEPM0010).
    pub fn from(vals: Vec<(String, Val)>) -> XdmResult<Params> {
        let p = Params {
            method: "xml".into(),
            indent: false,
            omit_xml_declaration: true,
            standalone: None,
            item_separator: None,
            encoding: None,
            version: None,
            undeclare_prefixes: false,
            cdata: Vec::new(),
            suppress: Vec::new(),
            character_map: Vec::new(),
            html_version: None,
            json_node_method: "xml".into(),
            allow_duplicate_names: false,
            escape_uri_attributes: true,
            include_content_type: true,
            doctype_public: None,
            doctype_system: None,
            normalization_form: None,
            xslt: false,
            byte_order_mark: false,
            media_type: None,
            libxslt_uri_attributes: false,
        };
        p.with(vals)
    }

    /// These parameters with VALS over them, checked.
    pub fn with(mut self, vals: Vec<(String, Val)>) -> XdmResult<Params> {
        let p = &mut self;
        for (name, v) in vals {
            match (name.as_str(), v) {
                ("method", Val::Str(s)) => p.method = s,
                ("json-node-output-method", Val::Str(s)) => p.json_node_method = s,
                ("indent", Val::Bool(b)) => p.indent = b.unwrap_or(false),
                ("omit-xml-declaration", Val::Bool(b)) => p.omit_xml_declaration = b.unwrap_or(true),
                ("standalone", Val::Bool(b)) => p.standalone = b,
                ("undeclare-prefixes", Val::Bool(b)) => p.undeclare_prefixes = b.unwrap_or(false),
                ("allow-duplicate-names", Val::Bool(b)) => p.allow_duplicate_names = b.unwrap_or(false),
                ("escape-uri-attributes", Val::Bool(b)) => p.escape_uri_attributes = b.unwrap_or(true),
                ("include-content-type", Val::Bool(b)) => p.include_content_type = b.unwrap_or(true),
                ("item-separator", Val::Str(s)) => p.item_separator = Some(s),
                ("encoding", Val::Str(s)) => p.encoding = Some(s),
                ("doctype-public", Val::Str(s)) => p.doctype_public = Some(s),
                ("doctype-system", Val::Str(s)) => p.doctype_system = Some(s),
                ("normalization-form", Val::Str(s)) => p.normalization_form = Some(s),
                ("byte-order-mark", Val::Bool(b)) => p.byte_order_mark = b.unwrap_or(false),
                ("media-type", Val::Str(s)) => p.media_type = Some(s),
                ("version", Val::Str(s)) => p.version = Some(s),
                ("html-version", Val::Dec(d)) => p.html_version = Some(d),
                ("cdata-section-elements", Val::QNames(q)) => p.cdata = q,
                ("suppress-indentation", Val::QNames(q)) => p.suppress = q,
                ("use-character-maps", Val::CharMap(m)) => p.character_map = m,
                _ => {}
            }
        }
        // an EQName in no namespace is the method of that local name
        if let Some(local) = p.method.strip_prefix("Q{}") {
            p.method = local.to_string();
        }
        // Serialization 3.1 §7.1: under the html method, "if the
        // html-version serialization parameter is absent, the version
        // parameter ... indicates the version of HTML"
        if p.method == "html" && p.html_version.is_none() {
            p.html_version = p.version.as_deref().and_then(|v| v.trim().parse::<f64>().ok());
        }
        if !matches!(p.method.as_str(), "xml" | "xhtml" | "html" | "text" | "json" | "adaptive") {
            return Err(XdmError::new("SEPM0016", format!("fn:serialize: output method \"{}\" is not supported", p.method)));
        }
        // Serialization 3.1 §5.1.? SEPM0009: omit-xml-declaration yes with
        // standalone other than omit
        if p.omit_xml_declaration && p.standalone.is_some() && matches!(p.method.as_str(), "xml" | "xhtml") {
            return Err(XdmError::new("SEPM0009", "omit-xml-declaration=yes with standalone other than omit"));
        }
        // Serialization 3.1 §5.1.8: undeclare-prefixes needs XML 1.1
        if p.undeclare_prefixes && p.version.as_deref().unwrap_or("1.0") == "1.0" && matches!(p.method.as_str(), "xml" | "xhtml") {
            return Err(XdmError::new("SEPM0010", "fn:serialize: undeclare-prefixes=yes with XML version 1.0"));
        }
        Ok(self)
    }
}

fn sepm17(why: String) -> XdmError {
    XdmError::new("SEPM0017", format!("fn:serialize: an invalid serialization parameters element ({why})"))
}

fn ns_of(n: &NodeRef<'_>) -> String {
    n.name().and_then(|q| q.namespace.as_deref()).unwrap_or("").to_string()
}

fn local_of(n: &NodeRef<'_>) -> String {
    n.name().map(|q| q.local.to_string()).unwrap_or_default()
}

/// A whitespace-separated list of EQNames in the element's namespace
/// context: an unprefixed name is in no namespace.
fn element_qnames(value: &str, e: &NodeRef<'_>) -> XdmResult<Vec<(String, String)>> {
    let ns = e.in_scope_namespaces();
    value
        .split_whitespace()
        .map(|t| {
            if let Some(rest) = t.strip_prefix("Q{") {
                let (u, l) = rest.split_once('}').ok_or_else(|| sepm17(format!("\"{t}\" is not a QName")))?;
                return Ok((u.to_string(), l.to_string()));
            }
            match t.split_once(':') {
                Some((p, l)) => {
                    let u = ns.iter().find(|(q, _)| q.as_ref() == p).map(|(_, u)| u.to_string()).ok_or_else(|| sepm17(format!("the prefix of \"{t}\" is not bound")))?;
                    Ok((u, l.to_string()))
                }
                None => Ok((String::new(), t.to_string())),
            }
        })
        .collect()
}

/// The output:serialization-parameters element form (Serialization 3.1
/// §3.1).
fn element_params(e: NodeRef<'_>) -> XdmResult<Vec<(String, Val)>> {
    if e.kind() != NodeKind::Element || ns_of(&e) != SER_NS || local_of(&e) != "serialization-parameters" {
        return Err(XdmError::new("XPTY0004", "fn:serialize: $params is neither a map nor an output:serialization-parameters element"));
    }
    if let Some(a) = e.attributes().find(|a| ns_of(a).is_empty()) {
        return Err(sepm17(format!("attribute {} on serialization-parameters", local_of(&a))));
    }
    let mut seen: Vec<(String, String)> = Vec::new();
    let mut out = Vec::new();
    for c in e.children().filter(|c| c.kind() == NodeKind::Element) {
        let (ns, local) = (ns_of(&c), local_of(&c));
        if seen.contains(&(ns.clone(), local.clone())) {
            return Err(XdmError::new("SEPM0019", format!("fn:serialize: parameter {local} given twice")));
        }
        seen.push((ns.clone(), local.clone()));
        if ns.is_empty() {
            return Err(sepm17(format!("{local} in no namespace")));
        }
        if ns != SER_NS {
            // an extension parameter this processor does not recognise
            continue;
        }
        let Some(t) = ty(&local) else { return Err(sepm17(format!("no parameter named {local}"))) };
        if t == Ty::CharMap {
            if let Some(a) = c.attributes().find(|a| ns_of(a).is_empty()) {
                return Err(sepm17(format!("attribute {} on use-character-maps", local_of(&a))));
            }
            let mut map: Vec<(char, String)> = Vec::new();
            for m in c.children().filter(|m| m.kind() == NodeKind::Element) {
                if ns_of(&m) != SER_NS || local_of(&m) != "character-map" {
                    return Err(sepm17(format!("{} inside use-character-maps", local_of(&m))));
                }
                let (mut ch, mut to) = (None, None);
                for a in m.attributes().filter(|a| ns_of(a).is_empty()) {
                    match local_of(&a).as_str() {
                        "character" => ch = Some(a.string_value()),
                        "map-string" => to = Some(a.string_value()),
                        other => return Err(sepm17(format!("attribute {other} on character-map"))),
                    }
                }
                let (Some(ch), Some(to)) = (ch, to) else { return Err(sepm17("a character-map without character and map-string".into())) };
                let mut cs = ch.chars();
                let (Some(k), None) = (cs.next(), cs.next()) else { return Err(sepm17(format!("character \"{ch}\" is not one character"))) };
                if map.iter().any(|(x, _)| *x == k) {
                    return Err(XdmError::new("SEPM0018", format!("fn:serialize: character '{k}' mapped twice")));
                }
                map.push((k, to));
            }
            out.push((local, Val::CharMap(map)));
            continue;
        }
        let mut value = None;
        for a in c.attributes().filter(|a| ns_of(a).is_empty()) {
            match local_of(&a).as_str() {
                "value" => value = Some(a.string_value()),
                other => return Err(sepm17(format!("attribute {other} on {local}"))),
            }
        }
        let Some(v) = value else { return Err(sepm17(format!("{local} without a value"))) };
        let val = match t {
            Ty::Boolean => {
                let s = v.trim_matches([' ', '\t', '\r', '\n']);
                match s {
                    "yes" | "true" | "1" => Val::Bool(Some(true)),
                    "no" | "false" | "0" => Val::Bool(Some(false)),
                    "omit" if local == "standalone" => Val::Bool(None),
                    _ => return Err(sepm17(format!("{local}=\"{v}\""))),
                }
            }
            Ty::QNames => Val::QNames(element_qnames(&v, &c)?),
            Ty::Decimal => Val::Dec(v.trim().parse().map_err(|_| sepm17(format!("{local}=\"{v}\"")))?),
            Ty::Method => {
                let s = v.trim();
                if !matches!(s, "xml" | "xhtml" | "html" | "text" | "json" | "adaptive") && !s.contains(':') {
                    return Err(sepm17(format!("{local}=\"{v}\"")));
                }
                Val::Str(s.to_string())
            }
            Ty::Str | Ty::CharMap => Val::Str(v),
        };
        out.push((local, val));
    }
    Ok(out)
}

fn type_err(name: &str, why: &str) -> XdmError {
    XdmError::new("XPTY0004", format!("fn:serialize: parameter {name}: {why}"))
}

fn stringish(a: &AtomicValue) -> Option<String> {
    match a {
        AtomicValue::String(s, _) | AtomicValue::UntypedAtomic(s) | AtomicValue::AnyUri(s) => Some(s.to_string()),
        _ => None,
    }
}

/// The map form: each entry whose key is a string and names a parameter
/// of the table, its value converted by the function conversion rules
/// (arrays flattened, an untypedAtomic cast) and checked, XPTY0004.
pub fn map_params(m: &xdm::rt::XMap<'_>) -> XdmResult<Vec<(String, Val)>> {
    let mut out = Vec::new();
    for (k, v) in &m.entries {
        let AtomicValue::String(name, _) = k else { continue };
        let Some(t) = ty(name) else { continue };
        let mut items: Vec<Item<'_>> = Vec::new();
        for i in v {
            match i {
                Item::Array(a) => a.iter().for_each(|m| items.extend(m.iter().cloned())),
                other => items.push(other.clone()),
            }
        }
        if t == Ty::CharMap {
            let [Item::Map(cm)] = items.as_slice() else {
                if items.is_empty() {
                    continue;
                }
                return Err(type_err(name, "not a map(xs:string, xs:string)"));
            };
            let mut map = Vec::new();
            for (ck, cv) in &cm.entries {
                let (AtomicValue::String(ks, _), [Item::Atomic(AtomicValue::String(vs, _))]) = (ck, cv.as_slice()) else {
                    return Err(type_err(name, "not a map(xs:string, xs:string)"));
                };
                let mut cs = ks.chars();
                let (Some(c), None) = (cs.next(), cs.next()) else {
                    return Err(XdmError::new("SEPM0016", format!("fn:serialize: a character map key must be one character, not \"{ks}\"")));
                };
                map.push((c, vs.to_string()));
            }
            out.push((name.to_string(), Val::CharMap(map)));
            continue;
        }
        if t != Ty::QNames && items.len() > 1 {
            return Err(type_err(name, "more than one value"));
        }
        let atom = |i: &Item<'_>| -> XdmResult<AtomicValue> {
            match i {
                Item::Atomic(a) => Ok(a.clone()),
                Item::Node(n) => Ok(AtomicValue::untyped(&n.string_value())),
                _ => Err(type_err(name, "not an atomic value")),
            }
        };
        let val = match t {
            Ty::QNames => Val::QNames(
                items
                    .iter()
                    .map(|i| match atom(i)? {
                        AtomicValue::QName(q) => Ok((q.namespace.as_deref().unwrap_or("").to_string(), q.local.to_string())),
                        _ => Err(type_err(name, "not an xs:QName")),
                    })
                    .collect::<XdmResult<_>>()?,
            ),
            _ if items.is_empty() => continue,
            Ty::Boolean => match atom(&items[0])? {
                AtomicValue::Boolean(b) => Val::Bool(Some(b)),
                AtomicValue::UntypedAtomic(s) => match s.trim() {
                    "true" | "1" => Val::Bool(Some(true)),
                    "false" | "0" => Val::Bool(Some(false)),
                    _ => return Err(XdmError::new("FORG0001", format!("fn:serialize: \"{s}\" is not an xs:boolean"))),
                },
                _ => return Err(type_err(name, "not an xs:boolean")),
            },
            Ty::Str => Val::Str(stringish(&atom(&items[0])?).ok_or_else(|| type_err(name, "not an xs:string"))?),
            Ty::Decimal => match atom(&items[0])? {
                AtomicValue::Integer(i) | AtomicValue::DerivedInteger(i, _) => Val::Dec(i.to_f64()),
                d @ AtomicValue::Decimal(_) => Val::Dec(xdm::rt::number(&d)),
                _ => return Err(type_err(name, "not an xs:decimal")),
            },
            Ty::Method => match atom(&items[0])? {
                AtomicValue::QName(q) => Val::Str(match q.namespace.as_deref() {
                    None | Some("") => q.local.to_string(),
                    Some(u) => format!("Q{{{u}}}{}", q.local),
                }),
                a => Val::Str(stringish(&a).ok_or_else(|| type_err(name, "not an xs:string or xs:QName"))?),
            },
            Ty::CharMap => unreachable!("handled above"),
        };
        out.push((name.to_string(), val));
    }
    Ok(out)
}

// ---- the xml family -----------------------------------------------------

/// N copied into B, its depth on the kernel's worklist, not the stack (cl
/// plan-0637: the recursion died at 12,388 nested elements natively); TOP
/// whether N is the item itself.
fn copy(n: NodeRef<'_>, b: &mut Builder, top: bool) {
    let item = n;
    let _ = n.walk::<std::convert::Infallible>(|v| {
        Ok(match v {
            Visit::Enter(n) => match n.kind() {
                NodeKind::Document => true,
                NodeKind::Element => {
                    b.start_element(n.name().expect("an element has a name").clone());
                    // an element item keeps every namespace in scope (XDM §6.2)
                    let ns = if top && n.is_same(&item) { n.in_scope_namespaces() } else { n.namespace_declarations().to_vec() };
                    for (p, u) in ns {
                        b.namespace(&p, &u);
                    }
                    for a in n.attributes() {
                        b.attribute(a.name().expect("named").clone(), &a.string_value());
                    }
                    true
                }
                NodeKind::Text => {
                    b.text(&n.string_value());
                    false
                }
                NodeKind::Comment => {
                    b.comment(&n.string_value());
                    false
                }
                NodeKind::ProcessingInstruction => {
                    b.processing_instruction(n.name().map(|q| q.local.as_ref()).unwrap_or(""), &n.string_value());
                    false
                }
                NodeKind::Attribute | NodeKind::Namespace => false,
            },
            Visit::Leave(n) => {
                if n.kind() == NodeKind::Element {
                    b.end_element();
                }
                false
            }
        })
    });
}

fn senr(what: &str) -> XdmError {
    XdmError::new("SENR0001", format!("fn:serialize: {what} cannot be serialized by this output method"))
}

/// Serialization 3.1 §2's sequence normalization, then the kernel's
/// serializer over the document it builds: arrays flattened, atomic values
/// written as text (adjacent ones a space apart, or every item separated
/// by item-separator), a document's children copied; an attribute, a map
/// or a function SENR0001.
pub fn xml_family(seq: &[Item<'_>], p: &Params) -> XdmResult<String> {
    let mut flat: Vec<Item<'_>> = Vec::new();
    fn flatten<'d>(i: &Item<'d>, out: &mut Vec<Item<'d>>) {
        match i {
            Item::Array(a) => a.iter().for_each(|m| m.iter().for_each(|x| flatten(x, out))),
            other => out.push(other.clone()),
        }
    }
    seq.iter().for_each(|i| flatten(i, &mut flat));
    let mut b = Builder::new();
    let mut prev_atomic = false;
    for (k, i) in flat.iter().enumerate() {
        if k > 0 {
            if let Some(s) = &p.item_separator {
                b.text(s);
            }
        }
        match i {
            Item::Atomic(a) => {
                if prev_atomic && p.item_separator.is_none() {
                    b.text(" ");
                }
                b.text(&Item::Atomic(a.clone()).string_value()?);
                prev_atomic = true;
            }
            Item::Node(n) => {
                if matches!(n.kind(), NodeKind::Attribute | NodeKind::Namespace) {
                    return Err(senr("an attribute or namespace node"));
                }
                copy(*n, &mut b, true);
                prev_atomic = false;
            }
            Item::Map(_) => return Err(senr("a map")),
            Item::Function(_) => return Err(senr("a function item")),
            Item::Array(_) => unreachable!("flattened"),
        }
    }
    b.check()?;
    let doc = b.finish();
    serialize_checked(&doc, p)
}

/// P as the kernel's serializer takes it.
fn kernel_params(p: &Params) -> SerializationParams {
    SerializationParams {
        omit_xml_declaration: p.omit_xml_declaration,
        indent: p.indent,
        method: match p.method.as_str() {
            "xhtml" => Method::Xhtml,
            "html" => Method::Html,
            "text" => Method::Text,
            _ => Method::Xml,
        },
        escape_uri_attributes: p.escape_uri_attributes,
        standalone: p.standalone,
        include_content_type: p.include_content_type,
        undeclare_prefixes: p.undeclare_prefixes,
        version: p.version.as_deref().map(xdm::serialize::intern_str),
        cdata_section_elements: xdm::serialize::intern_names(&p.cdata),
        suppress_indentation: xdm::serialize::intern_names(&p.suppress),
        character_map: xdm::serialize::intern_char_map(&p.character_map),
        html_version: p.html_version,
        // the kernel's parameters are 'static (plan-0043 S1: no drop glue):
        // each owned value is leaked once per distinct value (a stylesheet
        // has few)
        media_type: p.media_type.as_deref().map(xdm::serialize::intern_str),
        libxslt_uri_attributes: p.libxslt_uri_attributes,
        ..SerializationParams::default()
    }
}

/// OUT as P's encoding can hold it: a character it has not is a character
/// reference (a CDATA section split around it).
fn in_encoding(out: String, p: &Params) -> String {
    match p.encoding.as_deref().map(|e| e.trim().to_ascii_lowercase()) {
        Some(e) if (e == "us-ascii" || e == "ascii") && !out.is_ascii() => ascii_references(&out),
        Some(e) if (e == "iso-8859-1" || e == "latin1") && out.chars().any(|c| c as u32 > 0xFF) => references_above(&out, 0xFF),
        _ => out,
    }
}

/// A result tree serialized while it is being made (cl plan-0699): the text
/// [`serialize_document_checked`] gives of the whole tree, in parts, each
/// handed to SINK once what it is written from is finished, and the tree kept
/// to its open elements ([`Builder::drain`]). Where the parameters need the
/// whole tree — `indent' does, and so the html method's default — nothing is
/// let go and the text is one part, at the end.
///
/// With [`InParts::with_events`] the same drain gives an
/// [`xdm::events::EventSink`] the result's structure as it is let go (cl
/// plan-0730): the serializer one consumer of the drain, the events another
/// ([`xdm::events::Tee`]); where the text is held to the end, so are the
/// events. [`InParts::events_only`] serializes nothing, and so holds nothing
/// to the end. Its [`xdm::events::Complete`] for the principal result comes
/// after the last part was given; its [`xdm::events::Progress`], where asked
/// for, as each part is.
pub struct InParts<'s> {
    params: Params,
    /// The method is XSLT 3.0 §26's default, which the result's first element
    /// or text chooses.
    by_default: bool,
    writer: Option<xdm::serialize::Writer>,
    sink: Option<Box<dyn FnMut(&str) -> XdmResult<()> + 's>>,
    begun: bool,
    events: Option<xdm::events::Events>,
    /// The bytes given.
    given: u64,
    /// Progress: every so many input bytes, the input's count, the next
    /// threshold.
    progress: Option<(u64, std::rc::Rc<std::cell::Cell<u64>>, u64)>,
}

impl<'s> InParts<'s> {
    pub fn new(params: Params, by_default: bool, sink: impl FnMut(&str) -> XdmResult<()> + 's) -> InParts<'s> {
        InParts { params, by_default, writer: None, sink: Some(Box::new(sink)), begun: false, events: None, given: 0, progress: None }
    }

    /// A result given as events alone: nothing serialized, nothing held to
    /// the end.
    pub fn events_only(params: Params, by_default: bool, events: Box<dyn xdm::events::EventSink>) -> InParts<'s> {
        InParts { params, by_default, writer: None, sink: None, begun: false, events: Some(xdm::events::Events::new(events)), given: 0, progress: None }
    }

    /// The same parts given as events too.
    pub fn with_events(mut self, events: Box<dyn xdm::events::EventSink>) -> InParts<'s> {
        self.events = Some(xdm::events::Events::new(events));
        self
    }

    /// A progress event every EVERY bytes of the input INPUT counts (each
    /// part looks; off unless set).
    pub fn with_progress(mut self, every: u64, input: std::rc::Rc<std::cell::Cell<u64>>) -> InParts<'s> {
        self.progress = Some((every.max(1), input, every.max(1)));
        self
    }

    /// The event sink, for an event the drain does not make (a secondary
    /// result's completion).
    pub fn events(&mut self) -> Option<&mut xdm::events::Events> {
        self.events.as_mut()
    }

    /// Can these parameters be written in parts?
    pub fn streams(&self) -> bool {
        if self.sink.is_none() {
            return true;
        }
        // SEPM0004 (a document type declaration, or standalone, for a result
        // that is no document) is answered before any of it is written
        let whole = self.params.method == "xml" && (self.params.doctype_system.is_some() || self.params.standalone.is_some());
        !whole && matches!(self.params.method.as_str(), "xml" | "xhtml" | "html" | "text") && xdm::serialize::Writer::can(&kernel_params(&self.params))
    }

    /// Has any of it been given?
    pub fn begun(&self) -> bool {
        self.writer.is_some() || self.sink.is_none() && self.events.as_ref().is_some_and(|e| e.count > 0)
    }

    /// The parameters, where an instruction gave the result its own: until
    /// any of it has been written.
    pub fn set_params(&mut self, params: Params, by_default: bool) {
        if self.writer.is_none() {
            (self.params, self.by_default) = (params, by_default);
        }
    }

    /// What B has finished, written and let go of.
    pub fn part(&mut self, b: &mut Builder) -> XdmResult<()> {
        if self.sink.is_none() {
            self.choose(b);
            if let Some(e) = &mut self.events {
                if b.first_content().is_some() || e.count > 0 {
                    e.begin();
                    b.drain(e);
                }
            }
            self.progressed(false);
            return Ok(());
        }
        if self.writer.is_none() {
            // the first element or text is what the method is chosen by
            let Some(first) = b.first_content() else { return Ok(()) };
            if self.by_default {
                self.params.method = first.to_string();
                self.by_default = false;
            }
            if !self.streams() {
                return Ok(());
            }
            let p = self.params.clone();
            self.writer = Some(xdm::serialize::Writer::new(kernel_params(&self.params), Some(Box::new(move |n| doctype(n, &p)))));
        }
        let w = self.writer.as_mut().expect("made");
        match &mut self.events {
            Some(e) => {
                e.begin();
                b.drain(&mut xdm::events::Tee(w, e));
            }
            None => b.drain(w),
        }
        let text = w.take();
        self.give(text)?;
        self.progressed(false);
        Ok(())
    }

    /// The method XSLT 3.0 §26 chooses by the result's first element or text, once
    /// it is made (the events' completion names it).
    fn choose(&mut self, b: &Builder) {
        if self.by_default {
            if let Some(first) = b.first_content() {
                self.params.method = first.to_string();
                self.by_default = false;
            }
        }
    }

    /// A progress event, where one is asked for and due (FINAL: the last,
    /// whatever the threshold).
    fn progressed(&mut self, last: bool) {
        let (Some((every, input, next)), Some(e)) = (&mut self.progress, &mut self.events) else { return };
        let read = input.get();
        if read >= *next || last {
            while *next <= read {
                *next += *every;
            }
            let p = xdm::events::Progress { input_bytes: read, output_events: e.count, output_bytes: self.given };
            e.sink().progress(&p);
        }
    }

    fn give(&mut self, text: String) -> XdmResult<()> {
        if text.is_empty() {
            return Ok(());
        }
        let mut text = text;
        if self.params.xslt {
            text = in_encoding(text, &self.params);
            if !std::mem::replace(&mut self.begun, true) {
                let decl = "<?xml version=\"1.0\" encoding=\"UTF-8\"";
                if let (Some(e), Some(rest)) = (self.params.encoding.as_deref(), text.strip_prefix(decl)) {
                    text = format!("<?xml version=\"1.0\" encoding=\"{}\"{rest}", e.trim());
                }
                if self.params.byte_order_mark {
                    text.insert(0, '\u{feff}');
                }
            }
        }
        self.given += text.len() as u64;
        match &mut self.sink {
            Some(s) => s(&text),
            None => Ok(()),
        }
    }

    /// The result ended: what is left of B written; then, to the events, the
    /// document's end and the principal result's completion.
    pub fn finish(mut self, b: Builder) -> XdmResult<()> {
        match self.writer.take() {
            Some(mut w) => {
                match &mut self.events {
                    Some(e) => b.drain_all(&mut xdm::events::Tee(&mut w, e))?,
                    None => b.drain_all(&mut w)?,
                }
                let text = w.take();
                self.give(text)?;
            }
            None if self.sink.is_none() => {
                self.choose(&b);
                if let Some(e) = &mut self.events {
                    e.begin();
                    b.drain_all(e)?;
                }
            }
            None => {
                b.check()?;
                let doc = b.finish();
                if self.by_default {
                    self.params.method = xdm::builder::default_method(&doc).to_string();
                }
                let text = serialize_checked(&doc, &self.params)?;
                // held to the end: the events the tree is, then its text
                if let Some(e) = &mut self.events {
                    e.begin();
                    xdm::events::Drain::whole(e, doc.root_ref());
                }
                if self.sink.is_some() {
                    let s = text;
                    self.given += s.len() as u64;
                    (self.sink.as_mut().expect("there"))(&s)?;
                }
            }
        }
        self.progressed(true);
        if let Some(e) = &mut self.events {
            e.finish();
            let c = xdm::events::Complete {
                href: String::new(),
                output: None,
                method: self.params.method.clone(),
                events: e.count,
                bytes: self.sink.is_some().then_some(self.given),
            };
            e.sink().complete(&c);
        }
        Ok(())
    }
}

/// DOC serialized in parts as it would be were it being made, each node's end
/// a part: what holds [`InParts`] to [`serialize_document_checked`].
pub fn serialize_rebuilt(doc: &xdm::tree::Document, p: &Params, sink: &mut dyn FnMut(&str) -> XdmResult<()>) -> XdmResult<()> {
    let mut parts = InParts::new(p.clone(), false, sink);
    let mut b = Builder::new();
    doc.root_ref().walk(|v| {
        match v {
            xdm::tree::Visit::Enter(n) => match n.kind() {
                NodeKind::Element => {
                    b.start_element(n.name().expect("named").clone());
                    for (p, u) in n.namespace_declarations() {
                        b.namespace(p, u);
                    }
                    for a in n.attributes() {
                        b.attribute(a.name().expect("named").clone(), a.value().unwrap_or(""));
                    }
                }
                NodeKind::Text => {
                    let (t, mut at) = (n.value().unwrap_or(""), 0);
                    for (from, to) in n.escaping_disabled() {
                        b.text(&t[at..from]);
                        b.set_disable_escaping(true).text(&t[from..to]);
                        b.set_disable_escaping(false);
                        at = to;
                    }
                    b.text(&t[at..]);
                }
                NodeKind::Comment => {
                    b.comment(n.value().unwrap_or(""));
                }
                NodeKind::ProcessingInstruction => {
                    b.processing_instruction(&n.name().expect("named").local, n.value().unwrap_or(""));
                }
                _ => {}
            },
            xdm::tree::Visit::Leave(n) => {
                if n.kind() == NodeKind::Element {
                    b.end_element();
                }
            }
        }
        parts.part(&mut b).map(|()| true)
    })?;
    parts.finish(b)
}

/// DOC serialized with P (the kernel's serializer and the DOCTYPE), after
/// SEPM0004's check.
fn serialize_checked(doc: &std::rc::Rc<xdm::tree::Document>, p: &Params) -> XdmResult<String> {
    // Serialization 3.1 §5.1.? (xml): doctype-system, or standalone other
    // than omit, with text or more than one element at the top is SEPM0004
    if p.method == "xml" && (p.doctype_system.is_some() || p.standalone.is_some()) {
        let top: Vec<NodeRef<'_>> = doc.root_ref().children().collect();
        let elements = top.iter().filter(|c| c.kind() == NodeKind::Element).count();
        if elements > 1 || top.iter().any(|c| c.kind() == NodeKind::Text) {
            return Err(XdmError::new("SEPM0004", "doctype-system or standalone with a result that is no well-formed document"));
        }
    }
    let mut out = serialize_xml_checked(&doc.root(), &kernel_params(p))?;
    if p.xslt {
        out = in_encoding(out, p);
        if let Some(e) = p.encoding.as_deref() {
            let decl = "<?xml version=\"1.0\" encoding=\"UTF-8\"";
            if out.starts_with(decl) {
                out = format!("<?xml version=\"1.0\" encoding=\"{}\"{}", e.trim(), &out[decl.len()..]);
            }
        }
    }
    let out = with_doctype(out, doc, p);
    notice_serialization(doc, p, &out);
    Ok(if p.xslt && p.byte_order_mark { format!("\u{feff}{out}") } else { out })
}

/// What P asks of a result tree's serialization and does not get (cl
/// plan-0727): said of this result, never done to it.
fn notice_serialization(doc: &std::rc::Rc<xdm::tree::Document>, p: &Params, out: &str) {
    use xdm::notice::{met, DOCTYPE_QUOTE, HTML5_PREFIXES, ITEMS_AS_TREE, NORMALIZATION_FORM};
    if p.normalization_form.as_deref().is_some_and(|f| !f.eq_ignore_ascii_case("none")) && !out.is_ascii() && xdm::unicode::nfc(out) != out {
        met(NORMALIZATION_FORM);
    }
    if p.method == "json" && doc.root_ref().children().any(|c| c.kind() == NodeKind::Element) {
        met(ITEMS_AS_TREE);
    }
    if p.doctype_system.as_deref().is_some_and(|s| s.contains('"')) {
        met(DOCTYPE_QUOTE);
    }
    if matches!(p.method.as_str(), "html" | "xhtml") && p.html_version.is_none_or(|v| v >= 5.0) {
        const OWN: &[&str] = &["http://www.w3.org/1999/xhtml", "http://www.w3.org/2000/svg", "http://www.w3.org/1998/Math/MathML"];
        let root = doc.root_ref().children().find(|c| c.kind() == NodeKind::Element);
        let prefixed = |n: NodeRef<'_>| n.kind() == NodeKind::Element && n.name().is_some_and(|q| q.prefix.as_deref().is_some_and(|x| !x.is_empty()) && q.namespace.as_deref().is_some_and(|u| OWN.contains(&u)));
        if root.is_some_and(|r| prefixed(r) || r.descendants().into_iter().any(prefixed)) {
            met(HTML5_PREFIXES);
        }
    }
}

/// A result tree serialized with P (plan-0039: an XSLT principal or
/// secondary result, which is a tree already, so it is not normalized
/// again); an error as its text, which a caller that must not fail prints.
pub fn serialize_document(doc: &std::rc::Rc<xdm::tree::Document>, p: &Params) -> String {
    serialize_checked(doc, p).unwrap_or_else(|e| format!("{} {}", e.code, e.message))
}

/// [`serialize_document`], its error kept.
pub fn serialize_document_checked(doc: &std::rc::Rc<xdm::tree::Document>, p: &Params) -> XdmResult<String> {
    serialize_checked(doc, p)
}

/// The document type declaration (Serialization 3.1 §5.1.7, §6, §7.1):
/// before the first element, naming it, when doctype-system is given (the
/// html method also on doctype-public alone); `<!DOCTYPE html>` for HTML5
/// (html-version 5 under the html or xhtml method) before an `html`
/// element when no doctype-system is.
fn with_doctype(out: String, doc: &xdm::tree::Document, p: &Params) -> String {
    let Some(decl) = doc.root_ref().children().find(|c| c.kind() == NodeKind::Element).and_then(|f| doctype(f.name()?, p)) else { return out };
    // the first element's start tag: a `<` a name follows
    let bytes: Vec<char> = out.chars().collect();
    let at = (0..bytes.len()).find(|&i| bytes[i] == '<' && bytes.get(i + 1).is_some_and(|c| c.is_alphabetic() || *c == '_'));
    match at {
        Some(i) => {
            let head: String = bytes[..i].iter().collect();
            let tail: String = bytes[i..].iter().collect();
            format!("{head}{decl}{tail}")
        }
        None => out,
    }
}

/// The document type declaration before a first element NAME, with the line
/// end XSLT's has after it.
fn doctype(name: &xdm::tree::QName, p: &Params) -> Option<String> {
    let lexical = name.lexical();
    let html = matches!(p.method.as_str(), "html" | "xhtml");
    let decl = match (&p.doctype_system, &p.doctype_public) {
        (Some(sys), Some(public)) => format!("<!DOCTYPE {lexical} PUBLIC \"{public}\" \"{sys}\">"),
        (Some(sys), None) => format!("<!DOCTYPE {lexical} SYSTEM \"{sys}\">"),
        (None, Some(public)) if p.method == "html" => format!("<!DOCTYPE {lexical} PUBLIC \"{public}\">"),
        _ if html && p.html_version.is_some_and(|v| v >= 5.0) && name.local.eq_ignore_ascii_case("html") => format!("<!DOCTYPE {}>", if p.method == "html" { "html" } else { &lexical }),
        _ => return None,
    };
    Some(if p.xslt { format!("{decl}\n") } else { decl })
}

/// One node serialized as markup on its own, as the json and adaptive
/// methods write a node: no declaration, no indentation.
fn node_markup(n: NodeRef<'_>, method: &str) -> XdmResult<String> {
    let p = Params::from(vec![("method".into(), Val::Str(if method == "json" || method == "adaptive" { "xml".into() } else { method.into() }))])?;
    xml_family(&[Item::Node(n)], &p)
}

// ---- json (Serialization 3.1 §9) ----------------------------------------

fn json_string(s: &str, ascii: bool, out: &mut String) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '/' => out.push_str("\\/"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            c if (c as u32) < 0x20 || (0x7f..0xa0).contains(&(c as u32)) => out.push_str(&format!("\\u{:04X}", c as u32)),
            c if ascii && (c as u32) > 0xff => {
                let mut buf = [0u16; 2];
                for u in c.encode_utf16(&mut buf) {
                    out.push_str(&format!("\\u{:04X}", u));
                }
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

fn json_seq(s: &[Item<'_>], p: &Params, out: &mut String) -> XdmResult<()> {
    match s {
        [] => {
            out.push_str("null");
            Ok(())
        }
        [one] => json_item(one, p, out),
        _ => Err(XdmError::new("SERE0023", "fn:serialize: the json method cannot write a sequence of more than one item")),
    }
}

fn json_item(i: &Item<'_>, p: &Params, out: &mut String) -> XdmResult<()> {
    // characters past the encoding are written as escapes
    let ascii = p.encoding.as_deref().is_some_and(|e| !e.eq_ignore_ascii_case("utf-8") && !e.eq_ignore_ascii_case("utf-16"));
    match i {
        Item::Atomic(a) => match a {
            AtomicValue::Boolean(b) => out.push_str(if *b { "true" } else { "false" }),
            AtomicValue::Double(d) if !d.is_finite() => return Err(XdmError::new("SERE0020", "fn:serialize: NaN or infinity in JSON")),
            AtomicValue::Float(f) if !f.is_finite() => return Err(XdmError::new("SERE0020", "fn:serialize: NaN or infinity in JSON")),
            AtomicValue::Integer(_) | AtomicValue::DerivedInteger(..) | AtomicValue::Decimal(_) | AtomicValue::Double(_) | AtomicValue::Float(_) => {
                out.push_str(&i.string_value()?)
            }
            _ => json_string(&i.string_value()?, ascii, out),
        },
        Item::Node(n) => json_string(&node_markup(*n, &p.json_node_method)?, ascii, out),
        Item::Array(a) => {
            out.push('[');
            for (k, m) in a.iter().enumerate() {
                if k > 0 {
                    out.push(',');
                }
                json_seq(m, p, out)?;
            }
            out.push(']');
        }
        Item::Map(m) => {
            out.push('{');
            let mut keys: Vec<String> = Vec::new();
            for (k, (key, v)) in m.entries.iter().enumerate() {
                let name = Item::Atomic(key.clone()).string_value()?;
                if keys.contains(&name) && !p.allow_duplicate_names {
                    return Err(XdmError::new("SERE0022", format!("fn:serialize: the key \"{name}\" twice in a JSON object")));
                }
                if k > 0 {
                    out.push(',');
                }
                json_string(&name, ascii, out);
                out.push(':');
                json_seq(v, p, out)?;
                keys.push(name);
            }
            out.push('}');
        }
        Item::Function(_) => return Err(XdmError::new("SERE0021", "fn:serialize: a function item in JSON")),
    }
    Ok(())
}

// ---- adaptive (Serialization 3.1 §10) ------------------------------------

fn adaptive_seq(s: &[Item<'_>], out: &mut String) -> XdmResult<()> {
    match s {
        [one] => adaptive_item(one, out),
        _ => {
            out.push('(');
            for (k, i) in s.iter().enumerate() {
                if k > 0 {
                    out.push(',');
                }
                adaptive_item(i, out)?;
            }
            out.push(')');
            Ok(())
        }
    }
}

fn adaptive_item(i: &Item<'_>, out: &mut String) -> XdmResult<()> {
    match i {
        Item::Atomic(a) => match a {
            AtomicValue::Boolean(b) => out.push_str(if *b { "true()" } else { "false()" }),
            AtomicValue::Integer(_) | AtomicValue::DerivedInteger(..) | AtomicValue::Decimal(_) => out.push_str(&i.string_value()?),
            // Serialization 3.1 §10: an xs:double as a double literal, its
            // mantissa with a fraction and an exponent always (`1.0e0')
            AtomicValue::Double(x) if x.is_finite() => {
                let e = format!("{x:e}");
                let (m, exp) = e.split_once('e').unwrap_or((&e, "0"));
                out.push_str(m);
                if !m.contains('.') {
                    out.push_str(".0");
                }
                out.push('e');
                out.push_str(exp);
            }
            AtomicValue::Double(_) => out.push_str(&i.string_value()?),
            // …any other atomic value as its PRIMITIVE type's constructor
            // (xs:yearMonthDuration is an xs:duration)
            AtomicValue::Duration(_) => out.push_str(&format!("xs:duration(\"{}\")", i.string_value()?)),
            AtomicValue::String(..) | AtomicValue::UntypedAtomic(_) | AtomicValue::AnyUri(_) => {
                out.push('"');
                out.push_str(&i.string_value()?.replace('"', "\"\""));
                out.push('"');
            }
            AtomicValue::QName(q) => out.push_str(&format!("Q{{{}}}{}", q.namespace.as_deref().unwrap_or(""), q.local)),
            other => out.push_str(&format!("{}(\"{}\")", other.type_name(), i.string_value()?)),
        },
        Item::Node(n) if n.kind() == NodeKind::Namespace => {
            let p = n.name().map(|q| q.local.to_string()).unwrap_or_default();
            out.push_str(&format!("xmlns{}{p}=\"{}\"", if p.is_empty() { "" } else { ":" }, xdm::serialize::escape_attribute(&n.string_value())));
        }
        Item::Node(n) if n.kind() == NodeKind::Attribute => {
            out.push_str(&format!("{}=\"{}\"", n.name().map(|q| q.lexical()).unwrap_or_default(), xdm::serialize::escape_attribute(&n.string_value())));
        }
        Item::Node(n) => out.push_str(&node_markup(*n, "xml")?),
        Item::Array(a) => {
            out.push('[');
            for (k, m) in a.iter().enumerate() {
                if k > 0 {
                    out.push(',');
                }
                adaptive_seq(m, out)?;
            }
            out.push(']');
        }
        Item::Map(m) => {
            out.push_str("map{");
            for (k, (key, v)) in m.entries.iter().enumerate() {
                if k > 0 {
                    out.push(',');
                }
                adaptive_item(&Item::Atomic(key.clone()), out)?;
                out.push(':');
                adaptive_seq(v, out)?;
            }
            out.push('}');
        }
        Item::Function(f) => {
            // a name in a namespace with a conventional prefix is written
            // with it (`fn:exists#1'), any other as an EQName
            let name = f
                .name
                .as_ref()
                .map(|q| {
                    let ns = q.namespace.as_deref().unwrap_or("");
                    match crate::funcs::conventional_prefix(ns) {
                        p if !p.starts_with("Q{") => format!("{p}:{}", q.local),
                        _ => format!("Q{{{ns}}}{}", q.local),
                    }
                })
                .unwrap_or_else(|| "(anonymous-function)".into());
            out.push_str(&format!("{name}#{}", f.arity));
        }
    }
    Ok(())
}

/// fn:serialize($arg, $params).
pub fn serialize<'d>(arg: &[Item<'d>], params: Option<&[Item<'d>]>, _cx: &Cx<'_, 'd>) -> XdmResult<Seq<'d>> {
    let vals = match params {
        None | Some([]) => Vec::new(),
        Some([Item::Map(m)]) => map_params(m)?,
        Some([Item::Node(n)]) => element_params(*n)?,
        Some(_) => return Err(XdmError::new("XPTY0004", "fn:serialize: $params is neither a map nor an output:serialization-parameters element")),
    };
    let p = Params::from(vals)?;
    let out = match p.method.as_str() {
        "json" => {
            let mut s = String::new();
            json_seq(arg, &p, &mut s)?;
            s
        }
        "adaptive" => {
            let sep = p.item_separator.clone().unwrap_or_else(|| "\n".into());
            let mut parts = Vec::with_capacity(arg.len());
            for i in arg {
                let mut s = String::new();
                adaptive_item(i, &mut s)?;
                parts.push(s);
            }
            parts.join(&sep)
        }
        _ => xml_family(arg, &p)?,
    };
    Ok(vec![Item::Atomic(AtomicValue::String(Rc::from(out.as_str()), xdm::rt::StrType::Str))])
}

/// The parameters a query's output declarations give (`declare option
/// output:NAME "VALUE"`, plan-0032), each read by its type: SEPM0016 for a
/// value the parameter cannot take, SEPM0017 for a parameter document,
/// which is not read here.
fn declared_vals(pairs: &[(String, String)]) -> XdmResult<Vec<(String, Val)>> {
    let bad = |n: &str, v: &str| XdmError::new("SEPM0016", format!("output:{n} cannot be \"{v}\""));
    // query serialization keeps the XML declaration unless the query omits
    // it (XQuery 3.1 C.1's implementation-defined default, the CL engine's
    // XQ:SERIALIZE-QUERY-RESULT)
    let mut out = vec![("omit-xml-declaration".to_string(), Val::Bool(Some(false)))];
    for (name, value) in pairs {
        if name == "parameter-document" {
            return Err(crate::plan::not_yet_error("serialization", "a parameter document"));
        }
        let Some(t) = ty(name) else { continue };
        let v = value.trim();
        let val = match t {
            Ty::Boolean => match v {
                "yes" | "true" | "1" => Val::Bool(Some(true)),
                "no" | "false" | "0" => Val::Bool(Some(false)),
                "omit" if name == "standalone" => Val::Bool(None),
                _ => return Err(bad(name, value)),
            },
            Ty::Str => {
                if name == "normalization-form" && !matches!(v, "none" | "NFC") {
                    return Err(XdmError::new("SESU0011", format!("normalization-form {v} is not supported")));
                }
                if name == "encoding" && !v.eq_ignore_ascii_case("utf-8") && !v.eq_ignore_ascii_case("utf8") && !v.to_ascii_lowercase().starts_with("utf-16") && !v.eq_ignore_ascii_case("us-ascii") && !v.to_ascii_lowercase().starts_with("iso-8859") {
                    return Err(XdmError::new("SESU0007", format!("the encoding {v} is not supported")));
                }
                Val::Str(value.clone())
            }
            Ty::Decimal => Val::Dec(v.parse::<f64>().map_err(|_| bad(name, value))?),
            Ty::QNames => Val::QNames(
                v.split_whitespace()
                    .map(|q| match q.strip_prefix("Q{").and_then(|r| r.split_once('}')) {
                        Some((u, l)) => (u.to_string(), l.to_string()),
                        None => (String::new(), q.to_string()),
                    })
                    .collect(),
            ),
            Ty::Method => Val::Str(v.to_string()),
            Ty::CharMap => continue,
        };
        out.push((name.clone(), val));
    }
    Ok(out)
}

/// The output declarations checked: Err when serializing with them could
/// never succeed.
pub fn check_declared(pairs: &[(String, String)]) -> XdmResult<()> {
    match declared_vals(pairs) {
        Err(e) if e.code == crate::plan::NOT_YET => Ok(()),
        Err(e) => Err(e),
        Ok(vals) => Params::from(vals).map(|_| ()),
    }
}

/// RESULT serialized as a query's output declarations ask (the judge's
/// serialization assertions).
pub fn serialize_declared(result: &[Item<'_>], pairs: &[(String, String)]) -> XdmResult<String> {
    serialize_with(result, &declared_params(pairs)?)
}

/// The parameters a query's output declarations give (`declare option
/// output:NAME "VALUE"`), or an xsl:output's attributes (plan-0039 S2),
/// as PAIRS of name and value.
pub fn declared_params(pairs: &[(String, String)]) -> XdmResult<Params> {
    Params::from(declared_vals(pairs)?)
}

/// BASE with the declared PAIRS over it (xsl:result-document's attributes
/// over its output definition's, plan-0039).
pub fn declared_onto(base: &Params, pairs: &[(String, String)]) -> XdmResult<Params> {
    let mut vals = declared_vals(pairs)?;
    vals.retain(|(n, _)| pairs.iter().any(|(k, _)| k == n));
    base.clone().with(vals)
}

/// RESULT serialized with P (Serialization 3.1): the json and adaptive
/// methods here, the XML family through the kernel's serializer; then the
/// normalization form and the encoding's character references.
pub fn serialize_with(result: &[Item<'_>], p: &Params) -> XdmResult<String> {
    let text = match p.method.as_str() {
        "json" => {
            let mut s = String::new();
            json_seq(result, p, &mut s)?;
            s
        }
        "adaptive" => {
            let sep = p.item_separator.clone().unwrap_or_else(|| "\n".into());
            let mut parts = Vec::with_capacity(result.len());
            for i in result {
                let mut s = String::new();
                adaptive_item(i, &mut s)?;
                parts.push(s);
            }
            parts.join(&sep)
        }
        _ => xml_family(result, p)?,
    };
    // Serialization 3.1 §5.1.9, normalization-form: the serialized characters normalized
    let text = match p.normalization_form.as_deref() {
        Some("NFC") => xdm::unicode::normalize(&text, xdm::unicode::Form::Nfc),
        _ => text,
    };
    // an encoding that cannot hold a character writes it as a character
    // reference, a CDATA section split around it (Serialization 3.1 §5.1.3 `the serializer
    // MUST ... end the CDATA section ... and output the character using a
    // character reference')
    Ok(match p.encoding.as_deref() {
        Some(e) if e.eq_ignore_ascii_case("us-ascii") && !text.is_ascii() && !matches!(p.method.as_str(), "json" | "adaptive") => ascii_references(&text),
        _ => text,
    })
}

/// TEXT's non-ASCII characters as character references, inside a CDATA
/// section by closing and reopening it.
fn ascii_references(text: &str) -> String {
    references_above(text, 0x7F)
}

/// TEXT's characters above MAX as character references (CDATA split).
fn references_above(text: &str, max: u32) -> String {
    let mut out = String::with_capacity(text.len());
    let mut in_cdata = false;
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        if !in_cdata && rest.starts_with("<![CDATA[") {
            in_cdata = true;
            out.push_str("<![CDATA[");
            rest = &rest[9..];
            continue;
        }
        if in_cdata && rest.starts_with("]]>") {
            in_cdata = false;
            out.push_str("]]>");
            rest = &rest[3..];
            continue;
        }
        if c as u32 <= max {
            out.push(c);
        } else if in_cdata {
            out.push_str(&format!("]]>&#{};<![CDATA[", c as u32));
        } else {
            out.push_str(&format!("&#{};", c as u32));
        }
        rest = &rest[c.len_utf8()..];
    }
    out
}
