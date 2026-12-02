//! The JSON functions (F&O 3.1 §17.5): fn:parse-json, fn:json-doc,
//! fn:json-to-xml, fn:xml-to-json, ported from the CL engine
//! (src/fn/json.lisp). The reader is iterative, over an explicit stack of
//! the arrays and objects still open, so nesting is bounded by the heap and
//! not by the control stack (JSONTestSuite's 100,000 opening brackets);
//! json-to-xml walks the TEXT, as the engine does, keeping a number's
//! lexical form and duplicate keys, and parses the markup it writes into
//! the evaluation's arena.

use crate::ctx::{call_item, Cx};
use xdm::rt::{self, Item, Seq, XMap};
use xdm::{AtomicValue, Document, NodeKind, NodeRef, XdmError, XdmResult};

fn syntax(msg: impl Into<String>) -> XdmError {
    XdmError::new("FOJS0001", format!("JSON syntax error: {}", msg.into()))
}

/// Can CODE stand in an XDM string (XML 1.0 §2.2 less the noncharacters)?
fn valid_xdm(code: u32) -> bool {
    (code == 0x9 || code == 0xA || code == 0xD || (0x20..=0xD7FF).contains(&code) || (0xE000..=0xFFFD).contains(&code) || (0x10000..=0x10FFFF).contains(&code))
        && !(0xFDD0..=0xFDEF).contains(&code)
        && (code & 0xFFFE) != 0xFFFE
}

/// Is CODE a permitted character under 4.0 — any of XML 1.1's Char, the C0
/// controls and the noncharacters with it (the engine's
/// PERMITTED-40-CHARACTER-P; F&O 4.0's JSON character repertoire `requires
/// the set of permitted characters in the xs:string data type to include all
/// characters allowed by XML 1.1'; cl plan-0346 G3)? U+0000, U+FFFE,
/// U+FFFF and a lone surrogate still are not.
pub fn permitted_40(code: u32) -> bool {
    matches!(code, 0x1..=0xD7FF | 0xE000..=0xFFFD | 0x10000..=0x10FFFF)
}

/// "Special" under `escape' (F&O 3.1 §17.5.1): C0, DEL and C1, no XML
/// character, and the backslash.
fn special(code: u32) -> bool {
    code <= 0x1F || (0x7F..=0x9F).contains(&code) || code == 0x5C || !valid_xdm(code)
}

fn write_escaped_mode(out: &mut String, code: u32) {
    if !special(code) {
        out.push(char::from_u32(code).expect("valid"));
        return;
    }
    match code {
        0x5C => out.push_str("\\\\"),
        0x08 => out.push_str("\\b"),
        0x0C => out.push_str("\\f"),
        0x0A => out.push_str("\\n"),
        0x0D => out.push_str("\\r"),
        0x09 => out.push_str("\\t"),
        c => out.push_str(&format!("\\u{c:04X}")),
    }
}

/// The options parse-json and json-to-xml share, read and checked.
pub struct Opts<'a, 'd> {
    pub duplicates: String,
    pub escape: bool,
    pub fallback: Option<Item<'d>>,
    pub cx: &'a Cx<'a, 'd>,
}

struct Reader<'s, 'a, 'd> {
    s: &'s [char],
    i: usize,
    o: &'s Opts<'a, 'd>,
}

impl<'d> Reader<'_, '_, 'd> {
    fn ws(&mut self) {
        while self.i < self.s.len() && matches!(self.s[self.i], ' ' | '\t' | '\n' | '\r') {
            self.i += 1;
        }
    }

    fn invalid(&self, out: &mut String, text: &str) -> XdmResult<()> {
        match &self.o.fallback {
            Some(f) => {
                let r = call_item(f, vec![vec![Item::Atomic(AtomicValue::string(text))]], self.o.cx)?;
                for i in r {
                    out.push_str(&i.string_value()?);
                }
            }
            None => out.push('\u{FFFD}'),
        }
        Ok(())
    }

    /// Can CODE stand in the result string: [`valid_xdm`], and under 4.0
    /// every permitted character ([`permitted_40`]; the engine's
    /// JSON-VALID-XDM-CHAR-P).
    fn permitted(&self, code: u32) -> bool {
        valid_xdm(code) || (self.o.cx.dynx().xp40.get() && permitted_40(code))
    }

    fn emit(&self, out: &mut String, code: u32, text: &str) -> XdmResult<()> {
        if self.o.escape {
            write_escaped_mode(out, code);
        } else if self.permitted(code) {
            out.push(char::from_u32(code).expect("valid"));
        } else {
            self.invalid(out, text)?;
        }
        Ok(())
    }

    fn hex4(&self, at: usize) -> Option<u32> {
        let h: String = self.s.get(at..at + 4)?.iter().collect();
        if h.chars().all(|c| c.is_ascii_hexdigit()) {
            u32::from_str_radix(&h, 16).ok()
        } else {
            None
        }
    }

    /// A string from its opening quote; the position after its close.
    fn string(&mut self) -> XdmResult<String> {
        self.i += 1;
        let mut out = String::new();
        while self.i < self.s.len() {
            let c = self.s[self.i];
            match c {
                '"' => {
                    self.i += 1;
                    return Ok(out);
                }
                '\\' => {
                    self.i += 1;
                    let Some(&e) = self.s.get(self.i) else { return Err(syntax("unterminated escape")) };
                    match e {
                        '"' => self.emit(&mut out, 0x22, "\\\"")?,
                        '\\' => self.emit(&mut out, 0x5C, "\\\\")?,
                        '/' => self.emit(&mut out, 0x2F, "\\/")?,
                        'b' => self.emit(&mut out, 0x08, "\\b")?,
                        'f' => self.emit(&mut out, 0x0C, "\\f")?,
                        'n' => self.emit(&mut out, 0x0A, "\\n")?,
                        'r' => self.emit(&mut out, 0x0D, "\\r")?,
                        't' => self.emit(&mut out, 0x09, "\\t")?,
                        'u' => {
                            let code = self.hex4(self.i + 1).ok_or_else(|| syntax("\\u needs four hex digits"))?;
                            let lo = (0xD800..=0xDBFF).contains(&code).then(|| (self.s.get(self.i + 5) == Some(&'\\') && self.s.get(self.i + 6) == Some(&'u')).then(|| self.hex4(self.i + 7)).flatten()).flatten();
                            match lo {
                                Some(lo) if (0xDC00..=0xDFFF).contains(&lo) => {
                                    let cp = 0x10000 + (code - 0xD800) * 0x400 + (lo - 0xDC00);
                                    let text: String = self.s[self.i - 1..self.i + 11].iter().collect();
                                    self.emit(&mut out, cp, &text)?;
                                    self.i += 10;
                                }
                                _ => {
                                    let text: String = self.s[self.i - 1..self.i + 5].iter().collect();
                                    self.emit(&mut out, code, &text)?;
                                    self.i += 4;
                                }
                            }
                        }
                        other => return Err(syntax(format!("unknown escape \\{other}"))),
                    }
                    self.i += 1;
                }
                c if (c as u32) < 0x20 => return Err(syntax(format!("unescaped control character U+{:04X} in a string", c as u32))),
                c if self.o.escape => {
                    write_escaped_mode(&mut out, c as u32);
                    self.i += 1;
                }
                c if !self.permitted(c as u32) => {
                    self.invalid(&mut out, &format!("\\u{:04X}", c as u32))?;
                    self.i += 1;
                }
                c => {
                    out.push(c);
                    self.i += 1;
                }
            }
        }
        Err(syntax("unterminated string"))
    }

    /// A number's extent (RFC 8259's grammar), FOJS0001 when malformed.
    fn number_end(&mut self) -> XdmResult<usize> {
        let start = self.i;
        let mut i = self.i;
        let n = self.s.len();
        let digits = |i: &mut usize| {
            let from = *i;
            while *i < n && self.s[*i].is_ascii_digit() {
                *i += 1;
            }
            *i - from
        };
        if i < n && self.s[i] == '-' {
            i += 1;
        }
        let int_start = i;
        if digits(&mut i) == 0 {
            return Err(syntax("a number with no integer part"));
        }
        if self.s[int_start] == '0' && i - int_start > 1 {
            return Err(syntax("a number with a leading zero"));
        }
        if i < n && self.s[i] == '.' {
            i += 1;
            if digits(&mut i) == 0 {
                return Err(syntax("no digit after the point"));
            }
        }
        if i < n && (self.s[i] == 'e' || self.s[i] == 'E') {
            i += 1;
            if i < n && (self.s[i] == '+' || self.s[i] == '-') {
                i += 1;
            }
            if digits(&mut i) == 0 {
                return Err(syntax("no digit in the exponent"));
            }
        }
        let _ = start;
        Ok(i)
    }

    fn literal(&mut self, word: &str) -> XdmResult<()> {
        let w: Vec<char> = word.chars().collect();
        if self.s.get(self.i..self.i + w.len()) == Some(&w[..]) {
            self.i += w.len();
            Ok(())
        } else {
            Err(syntax(format!("expected {word}")))
        }
    }
}

enum Frame<'d> {
    Array(Vec<Seq<'d>>),
    Object(XMap<'d>, String),
}

/// fn:parse-json's reading of S (F&O 3.1 §17.5.1).
/// The JSON functions' asks and reads (cl plan-0469, decisions 751 and
/// 752): the text's characters, four bytes each, before they are listed;
/// then each value as it is made, and the deadline read, in the name of
/// the builtin running (or DOOR).
fn grow(bytes: usize, door: &str) -> XdmResult<()> {
    xdm::metered::ask_running(bytes, door)?;
    xdm::metered::due_running(1, door)
}

pub fn parse<'d>(text: &str, o: &Opts<'_, 'd>) -> XdmResult<Seq<'d>> {
    xdm::metered::ask_running(4 * text.len(), "fn:parse-json")?;
    let s: Vec<char> = text.strip_prefix('\u{FEFF}').unwrap_or(text).chars().collect();
    let mut r = Reader { s: &s, i: 0, o };
    let mut stack: Vec<Frame<'d>> = Vec::new();
    loop {
        // open a value
        r.ws();
        let Some(&c) = r.s.get(r.i) else { return Err(syntax("expected a value, got the end")) };
        grow(2 * crate::funcs::ITEM, "fn:parse-json")?;
        let mut val: Option<Seq<'d>> = match c {
            '{' => {
                r.i += 1;
                r.ws();
                if r.s.get(r.i) == Some(&'}') {
                    r.i += 1;
                    Some(vec![rt::map_item(XMap::default())])
                } else {
                    let key = member_key(&mut r)?;
                    stack.push(Frame::Object(XMap::default(), key));
                    None
                }
            }
            '[' => {
                r.i += 1;
                r.ws();
                if r.s.get(r.i) == Some(&']') {
                    r.i += 1;
                    Some(vec![rt::array_item(Vec::new())])
                } else {
                    stack.push(Frame::Array(Vec::new()));
                    None
                }
            }
            '"' => Some(rt::string(&r.string()?)),
            '-' | '0'..='9' => {
                let end = r.number_end()?;
                let lex: String = r.s[r.i..end].iter().collect();
                r.i = end;
                Some(rt::double(lex.parse::<f64>().map_err(|_| syntax("a malformed number"))?))
            }
            't' => {
                r.literal("true")?;
                Some(rt::boolean(true))
            }
            'f' => {
                r.literal("false")?;
                Some(rt::boolean(false))
            }
            'n' => {
                r.literal("null")?;
                Some(Vec::new())
            }
            other => return Err(syntax(format!("unexpected character {other:?}"))),
        };
        // hand finished values to the open frames
        while let Some(v) = val.take() {
            let Some(top) = stack.last_mut() else {
                r.ws();
                if r.i < r.s.len() {
                    return Err(syntax("unexpected trailing content"));
                }
                return Ok(v);
            };
            match top {
                Frame::Array(items) => {
                    items.push(v);
                    r.ws();
                    match r.s.get(r.i) {
                        Some(',') => r.i += 1,
                        Some(']') => {
                            r.i += 1;
                            let Some(Frame::Array(items)) = stack.pop() else { unreachable!() };
                            val = Some(vec![rt::array_item(items)]);
                        }
                        _ => return Err(syntax("expected ',' or ']' in an array")),
                    }
                }
                Frame::Object(map, key) => {
                    let k = AtomicValue::string(key);
                    if map.get(&k).is_some() {
                        match o.duplicates.as_str() {
                            "use-last" => map.put(k, v),
                            "reject" => return Err(XdmError::new("FOJS0003", format!("fn:parse-json: duplicate key \"{key}\""))),
                            _ => {}
                        }
                    } else {
                        map.entries.push((k, v));
                    }
                    r.ws();
                    match r.s.get(r.i) {
                        Some(',') => {
                            r.i += 1;
                            let next = member_key(&mut r)?;
                            if let Some(Frame::Object(_, key)) = stack.last_mut() {
                                *key = next;
                            }
                        }
                        Some('}') => {
                            r.i += 1;
                            let Some(Frame::Object(map, _)) = stack.pop() else { unreachable!() };
                            val = Some(vec![rt::map_item(map)]);
                        }
                        _ => return Err(syntax("expected ',' or '}' in an object")),
                    }
                }
            }
        }
    }
}

fn member_key(r: &mut Reader<'_, '_, '_>) -> XdmResult<String> {
    r.ws();
    if r.s.get(r.i) != Some(&'"') {
        return Err(syntax("expected a string key"));
    }
    let k = r.string()?;
    r.ws();
    if r.s.get(r.i) != Some(&':') {
        return Err(syntax("expected ':' after an object key"));
    }
    r.i += 1;
    Ok(k)
}

// ---- options -----------------------------------------------------------

fn option<'d>(m: Option<&XMap<'d>>, key: &str) -> Option<Seq<'d>> {
    m.and_then(|m| m.get(&AtomicValue::string(key)).cloned())
}

fn boolean_option(m: Option<&XMap<'_>>, key: &str, what: &str) -> XdmResult<Option<bool>> {
    match option(m, key) {
        None => Ok(None),
        Some(v) => match v.as_slice() {
            [Item::Atomic(AtomicValue::Boolean(b))] => Ok(Some(*b)),
            _ => Err(XdmError::new("XPTY0004", format!("{what}: option \"{key}\" requires a single xs:boolean"))),
        },
    }
}

/// The options map of a JSON function, checked in the specification's
/// order: each option's type (XPTY0004), then its value (FOJS0005).
pub fn read_options<'a, 'd>(options: Option<&[Item<'d>]>, json_to_xml: bool, cx: &'a Cx<'a, 'd>) -> XdmResult<(Opts<'a, 'd>, bool)> {
    let what = if json_to_xml { "fn:json-to-xml" } else { "fn:parse-json" };
    let m = match options {
        None | Some([]) => None,
        Some([Item::Map(m)]) => Some(&**m),
        Some(_) => return Err(XdmError::new("XPTY0004", format!("{what}: the options are not a map"))),
    };
    boolean_option(m, "liberal", what)?;
    let escape = boolean_option(m, "escape", what)?.unwrap_or(false);
    let validate = if json_to_xml { boolean_option(m, "validate", what)?.unwrap_or(false) } else { false };
    let duplicates = match option(m, "duplicates") {
        None => (if json_to_xml { if validate { "reject" } else { "retain" } } else { "use-first" }).to_string(),
        Some(v) => match crate::funcs::atomize(v)?.as_slice() {
            [Item::Atomic(AtomicValue::String(s, _) | AtomicValue::UntypedAtomic(s))] => s.to_string(),
            _ => return Err(XdmError::new("XPTY0004", format!("{what}: option \"duplicates\" requires an xs:string"))),
        },
    };
    let fallback = match option(m, "fallback") {
        None => None,
        Some(v) => match v.as_slice() {
            [f @ Item::Function(fi)] if fi.arity == 1 => Some(f.clone()),
            _ => return Err(XdmError::new("XPTY0004", format!("{what}: option \"fallback\" requires a function(xs:string) as xs:string"))),
        },
    };
    let allowed: &[&str] = if json_to_xml { &["reject", "use-first", "retain"] } else { &["reject", "use-first", "use-last"] };
    if !allowed.contains(&duplicates.as_str()) {
        return Err(XdmError::new("FOJS0005", format!("{what}: invalid duplicates option \"{duplicates}\"")));
    }
    if escape && fallback.is_some() {
        return Err(XdmError::new("FOJS0005", format!("{what}: escape and fallback are mutually exclusive")));
    }
    if validate {
        if duplicates == "retain" {
            return Err(XdmError::new("FOJS0005", format!("{what}: validate with duplicates=retain")));
        }
        return Err(XdmError::new("FOJS0004", format!("{what}: validate needs a schema-aware processor")));
    }
    Ok((Opts { duplicates, escape, fallback, cx }, validate))
}

// ---- json-to-xml ---------------------------------------------------------

fn xml_escape(s: &str, attr: bool, out: &mut String) {
    for c in s.chars() {
        match c {
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '&' => out.push_str("&amp;"),
            '"' if attr => out.push_str("&quot;"),
            '\r' => out.push_str("&#13;"),
            '\t' if attr => out.push_str("&#9;"),
            '\n' if attr => out.push_str("&#10;"),
            c => out.push(c),
        }
    }
}

enum XFrame {
    Map { keys: std::collections::HashSet<String>, discard: bool },
    Array { discard: bool },
}

/// fn:json-to-xml's markup for TEXT (F&O 3.1 §17.5.3).
pub fn to_xml_text(text: &str, o: &Opts<'_, '_>) -> XdmResult<String> {
    xdm::metered::ask_running(4 * text.len(), "fn:json-to-xml")?;
    let s: Vec<char> = text.strip_prefix('\u{FEFF}').unwrap_or(text).chars().collect();
    let mut r = Reader { s: &s, i: 0, o };
    let mut out = String::new();
    let mut stack: Vec<XFrame> = Vec::new();
    let mut root = " xmlns=\"http://www.w3.org/2005/xpath-functions\"".to_string();
    let mut key: Option<String> = None;
    let mut discard = false;
    loop {
        r.ws();
        let Some(&c) = r.s.get(r.i) else { return Err(syntax("expected a value, got the end")) };
        // a value's markup: its key escaped, its name twice, its number
        grow(6 * key.as_deref().map_or(0, str::len) + 64, "fn:json-to-xml")?;
        let mut attrs = std::mem::take(&mut root);
        if let Some(k) = &key {
            attrs.push_str(" key=\"");
            xml_escape(k, true, &mut attrs);
            attrs.push('"');
            if o.escape && k.contains('\\') {
                attrs.push_str(" escaped-key=\"true\"");
            }
        }
        let w = |s: &str, out: &mut String| {
            if !discard {
                out.push_str(s)
            }
        };
        let mut closed = false;
        match c {
            '{' | '[' => {
                let (name, close) = if c == '{' { ("map", '}') } else { ("array", ']') };
                w(&format!("<{name}{attrs}>"), &mut out);
                r.i += 1;
                r.ws();
                if r.s.get(r.i) == Some(&close) {
                    r.i += 1;
                    w(&format!("</{name}>"), &mut out);
                    closed = true;
                } else if c == '{' {
                    let mut keys = std::collections::HashSet::new();
                    let k = member_key(&mut r)?;
                    let d = discard;
                    keys.insert(k.clone());
                    stack.push(XFrame::Map { keys, discard: d });
                    key = Some(k);
                } else {
                    stack.push(XFrame::Array { discard });
                    key = None;
                }
            }
            '"' => {
                let v = r.string()?;
                // a string escaped: at most six bytes (`&quot;') a byte
                xdm::metered::ask_running(2 * 6 * v.len(), "fn:json-to-xml")?;
                let mut body = String::new();
                xml_escape(&v, false, &mut body);
                let esc = if o.escape && v.contains('\\') { " escaped=\"true\"" } else { "" };
                w(&format!("<string{attrs}{esc}>{body}</string>"), &mut out);
                closed = true;
            }
            '-' | '0'..='9' => {
                let end = r.number_end()?;
                let lex: String = r.s[r.i..end].iter().collect();
                r.i = end;
                w(&format!("<number{attrs}>{lex}</number>"), &mut out);
                closed = true;
            }
            't' | 'f' => {
                let v = if c == 't' { "true" } else { "false" };
                r.literal(v)?;
                w(&format!("<boolean{attrs}>{v}</boolean>"), &mut out);
                closed = true;
            }
            'n' => {
                r.literal("null")?;
                w(&format!("<null{attrs}/>"), &mut out);
                closed = true;
            }
            other => return Err(syntax(format!("unexpected character {other:?}"))),
        }
        // after a finished value: the next member, or close frames
        while closed {
            let Some(top) = stack.last_mut() else {
                r.ws();
                if r.i < r.s.len() {
                    return Err(syntax("unexpected trailing content"));
                }
                return Ok(out);
            };
            r.ws();
            let (frame_discard, is_map) = match top {
                XFrame::Map { discard, .. } => (*discard, true),
                XFrame::Array { discard } => (*discard, false),
            };
            match r.s.get(r.i) {
                Some(',') => {
                    r.i += 1;
                    discard = frame_discard;
                    if is_map {
                        let k = member_key(&mut r)?;
                        if let XFrame::Map { keys, .. } = top {
                            if !keys.insert(k.clone()) {
                                match o.duplicates.as_str() {
                                    "reject" => return Err(XdmError::new("FOJS0003", format!("fn:json-to-xml: duplicate key \"{k}\""))),
                                    "use-first" => discard = true,
                                    _ => {}
                                }
                            }
                        }
                        key = Some(k);
                    } else {
                        key = None;
                    }
                    closed = false;
                }
                Some(c) if (*c == '}' && is_map) || (*c == ']' && !is_map) => {
                    r.i += 1;
                    stack.pop();
                    if !frame_discard {
                        out.push_str(if is_map { "</map>" } else { "</array>" });
                    }
                    discard = frame_discard;
                }
                _ => return Err(syntax(if is_map { "expected ',' or '}' in an object" } else { "expected ',' or ']' in an array" })),
            }
        }
    }
}

/// fn:json-to-xml: the markup parsed into the evaluation's arena, its base
/// URI the static base URI.
pub fn json_to_xml<'d>(text: &str, o: &Opts<'_, 'd>, cx: &Cx<'_, 'd>) -> XdmResult<Seq<'d>> {
    let markup = to_xml_text(text, o)?;
    let doc = match cx.dynx().base.borrow().as_deref() {
        Some(b) => Document::parse_at(&markup, b)?,
        None => Document::parse(&markup)?,
    };
    let arena = cx.dynx().arena.ok_or_else(|| crate::plan::not_yet_error("environment", "a tree built without an arena"))?;
    Ok(vec![Item::Node(arena.alloc(doc).root_ref())])
}

// ---- xml-to-json ---------------------------------------------------------

const FN: &str = "http://www.w3.org/2005/xpath-functions";

fn fojs6(msg: impl Into<String>) -> XdmError {
    XdmError::new("FOJS0006", format!("fn:xml-to-json: {}", msg.into()))
}

fn bool_lexical(s: &str) -> Option<bool> {
    match s.trim_matches(|c| matches!(c, ' ' | '\t' | '\n' | '\r')) {
        "true" | "1" => Some(true),
        "false" | "0" => Some(false),
        _ => None,
    }
}

fn local(n: NodeRef<'_>) -> String {
    n.name().map(|q| q.local.to_string()).unwrap_or_default()
}

fn no_ns_attr(n: NodeRef<'_>, name: &str) -> Option<String> {
    n.attributes().find(|a| a.name().is_some_and(|q| q.namespace.as_deref().unwrap_or("").is_empty() && &*q.local == name)).map(|a| a.string_value())
}

fn unescape_json(s: &str) -> String {
    let c: Vec<char> = s.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    let hex = |at: usize| -> Option<u32> {
        let h: String = c.get(at..at + 4)?.iter().collect();
        u32::from_str_radix(&h, 16).ok()
    };
    while i < c.len() {
        if c[i] == '\\' && i + 1 < c.len() {
            let simple = match c[i + 1] {
                '"' => Some('"'),
                '\\' => Some('\\'),
                '/' => Some('/'),
                'b' => Some('\u{8}'),
                'f' => Some('\u{C}'),
                'n' => Some('\n'),
                'r' => Some('\r'),
                't' => Some('\t'),
                _ => None,
            };
            if let Some(ch) = simple {
                out.push(ch);
                i += 2;
                continue;
            }
            if c[i + 1] == 'u' {
                if let Some(hi) = hex(i + 2) {
                    if (0xD800..=0xDBFF).contains(&hi) && c.get(i + 6) == Some(&'\\') && c.get(i + 7) == Some(&'u') {
                        if let Some(lo) = hex(i + 8).filter(|lo| (0xDC00..=0xDFFF).contains(lo)) {
                            out.extend(char::from_u32(0x10000 + ((hi - 0xD800) << 10) + (lo - 0xDC00)));
                            i += 12;
                            continue;
                        }
                    }
                    out.push(char::from_u32(hi).unwrap_or('\u{FFFD}'));
                    i += 6;
                    continue;
                }
            }
        }
        out.push(c[i]);
        i += 1;
    }
    out
}

fn normalized_key(n: NodeRef<'_>) -> Option<String> {
    let k = no_ns_attr(n, "key")?;
    Some(if no_ns_attr(n, "escaped-key").and_then(|v| bool_lexical(&v)) == Some(true) { unescape_json(&k) } else { k })
}

/// A map or array whose children are being checked: the next, whether a
/// map, and the normalized keys seen.
struct CheckOpen<'d> {
    node: NodeRef<'d>,
    elements: Vec<NodeRef<'d>>,
    next: usize,
    map: bool,
    seen: std::collections::HashSet<String>,
}

impl CheckOpen<'_> {
    /// Child C checked whole: a map's key is then its own.
    fn finished(&mut self, c: NodeRef<'_>) -> XdmResult<()> {
        if self.map && !self.seen.insert(normalized_key(c).unwrap_or_default()) {
            return Err(fojs6("a map has two children with one normalized key"));
        }
        Ok(())
    }
}

/// N checked as the XML representation of JSON, depth first, each map's
/// and array's remaining children on the kernel's worklist, not the stack
/// (cl plan-0637: the recursion died at 16,260 nested arrays natively), in
/// the recursion's order: [`check_start`] for a node, then each child
/// checked whole before its key is compared with its siblings'.
#[inline(never)]
fn check(n: NodeRef<'_>, in_map: bool, top: bool) -> XdmResult<()> {
    let mut open: xdm::pending::Pending<CheckOpen<'_>> = xdm::pending::Pending::new();
    if let Some(o) = check_start(n, in_map, top)? {
        open.push(o);
    }
    while let Some(f) = open.top() {
        let Some(c) = f.elements.get(f.next).copied() else {
            let done = open.pop().expect("the top").node;
            if let Some(parent) = open.top() {
                parent.finished(done)?;
            }
            continue;
        };
        f.next += 1;
        let map = f.map;
        match check_start(c, map, false)? {
            Some(o) => open.push(o),
            None => open.top().expect("the parent").finished(c)?,
        }
    }
    Ok(())
}

/// N's own checks, before its children's: a map's or an array's frame, or
/// none.
fn check_start<'d>(n: NodeRef<'d>, in_map: bool, top: bool) -> XdmResult<Option<CheckOpen<'d>>> {
    let l = local(n);
    if n.name().and_then(|q| q.namespace.clone()).as_deref() != Some(FN) || !["map", "array", "string", "number", "boolean", "null"].contains(&l.as_str()) {
        return Err(fojs6(format!("{l} is not an element of the XML representation of JSON")));
    }
    for a in n.attributes() {
        let q = a.name().expect("an attribute has a name");
        let ns = q.namespace.as_deref().unwrap_or("");
        if !ns.is_empty() && ns != FN {
            continue;
        }
        let name = &*q.local;
        let no_ns = ns.is_empty();
        if no_ns && name == "key" && (in_map || top) {
        } else if no_ns && name == "escaped-key" && (in_map || top) {
            bool_lexical(&a.string_value()).ok_or_else(|| fojs6("escaped-key is not an xs:boolean"))?;
        } else if no_ns && name == "escaped" && l == "string" {
            bool_lexical(&a.string_value()).ok_or_else(|| fojs6("escaped is not an xs:boolean"))?;
        } else {
            return Err(fojs6(format!("attribute {name} is not allowed on {l}")));
        }
    }
    if in_map && normalized_key(n).is_none() {
        return Err(fojs6("a child of map has no key attribute"));
    }
    let elements: Vec<_> = n.children().filter(|c| c.kind() == NodeKind::Element).collect();
    let blank = n.children().all(|c| c.kind() != NodeKind::Text || c.string_value().trim_matches(|c| matches!(c, ' ' | '\t' | '\n' | '\r')).is_empty());
    match l.as_str() {
        "map" | "array" => {
            if !blank {
                return Err(fojs6(format!("{l} has text content")));
            }
            return Ok(Some(CheckOpen { node: n, elements, next: 0, map: l == "map", seen: std::collections::HashSet::new() }));
        }
        _ if !elements.is_empty() => return Err(fojs6(format!("{l} has element content"))),
        "number" => {
            let t = n.string_value();
            let t = t.trim_matches(|c| matches!(c, ' ' | '\t' | '\n' | '\r'));
            let ok = !matches!(t, "NaN" | "INF" | "-INF" | "+INF") && crate::funcs::cast_atomic(AtomicValue::string(t), "double").is_ok();
            if !ok {
                return Err(fojs6(format!("number content \"{t}\" is not a finite xs:double")));
            }
        }
        "boolean" => {
            bool_lexical(&n.string_value()).ok_or_else(|| fojs6("boolean content is not an xs:boolean"))?;
        }
        "null" if !blank => return Err(fojs6("null has content")),
        _ => {}
    }
    Ok(None)
}

fn json_string(s: &str, out: &mut String) -> XdmResult<()> {
    for (k, c) in s.chars().enumerate() {
        // the deadline read every STRIDE characters (cl plan-0469)
        if k > 0 && k % xdm::metered::STRIDE == 0 {
            xdm::metered::due_running(xdm::metered::STRIDE, "fn:xml-to-json")?;
        }
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '/' => out.push_str("\\/"),
            '\u{8}' => out.push_str("\\b"),
            '\u{C}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 || (0x7F..=0x9F).contains(&(c as u32)) => out.push_str(&format!("\\u{:04X}", c as u32)),
            c if (c as u32) > 0xFFFF => {
                let v = c as u32 - 0x10000;
                out.push_str(&format!("\\u{:04X}\\u{:04X}", 0xD800 + (v >> 10), 0xDC00 + (v & 0x3FF)));
            }
            c => out.push(c),
        }
    }
    Ok(())
}

/// Escaped content: valid JSON escapes kept, raw characters escaped, an
/// invalid escape FOJS0007.
fn json_string_preserving(s: &str, out: &mut String) -> XdmResult<()> {
    let c: Vec<char> = s.chars().collect();
    let mut i = 0;
    while i < c.len() {
        if c[i] == '\\' {
            if let Some(n) = c.get(i + 1) {
                if "\"\\/bfnrt".contains(*n) {
                    out.push('\\');
                    out.push(*n);
                    i += 2;
                    continue;
                }
                if *n == 'u' && c.get(i + 2..i + 6).is_some_and(|h| h.iter().all(|x| x.is_ascii_hexdigit())) {
                    out.extend(&c[i..i + 6]);
                    i += 6;
                    continue;
                }
            }
            return Err(XdmError::new("FOJS0007", "fn:xml-to-json: an invalid JSON escape in escaped content"));
        }
        json_string(&c[i].to_string(), out)?;
        i += 1;
    }
    Ok(())
}

/// fn:xml-to-json's name in a quota's refusal.
const XML_TO_JSON: &str = "fn:xml-to-json";

/// A map or array being written: its element children, the next, whether
/// a map.
type JsonOpen<'d> = (Vec<NodeRef<'d>>, usize, bool);

/// N's JSON, its open maps and arrays on the kernel's worklist, not the
/// stack (cl plan-0637: the recursion died at 16,260 nested arrays
/// natively): [`json_start`] for each node, then each member's key and
/// separator, then the closing bracket.
#[inline(never)]
fn write_json(n: NodeRef<'_>, out: &mut String) -> XdmResult<()> {
    let mut open: xdm::pending::Pending<JsonOpen<'_>> = xdm::pending::Pending::new();
    if let Some(o) = json_start(n, out)? {
        open.push(o);
    }
    while let Some(top) = open.top() {
        let i = top.1;
        let Some(c) = top.0.get(i).copied() else {
            let (_, _, map) = open.pop().expect("the top");
            out.push(if map { '}' } else { ']' });
            continue;
        };
        top.1 += 1;
        if i > 0 {
            out.push(',');
        }
        if top.2 {
            let k = no_ns_attr(c, "key").unwrap_or_default();
            xdm::metered::ask_running(6 * k.len() + 3, XML_TO_JSON)?;
            out.push('"');
            if no_ns_attr(c, "escaped-key").and_then(|v| bool_lexical(&v)) == Some(true) {
                json_string_preserving(&k, out)?;
            } else {
                json_string(&k, out)?;
            }
            out.push_str("\":");
        }
        if let Some(o) = json_start(c, out)? {
            open.push(o);
        }
    }
    Ok(())
}

/// N's JSON up to its members: a map's or an array's opening bracket and
/// its frame, or the whole of any other.
fn json_start<'d>(n: NodeRef<'d>, out: &mut String) -> XdmResult<Option<JsonOpen<'d>>> {
    // each node read with the deadline; a string's or a key's JSON asked
    // for before it is written, at most six bytes (`\u0001') a byte (cl
    // plan-0469)
    xdm::metered::due_running(1, XML_TO_JSON)?;
    let l = local(n);
    let kids: Vec<_> = n.children().filter(|c| c.kind() == NodeKind::Element).collect();
    match l.as_str() {
        "map" | "array" => {
            out.push(if l == "map" { '{' } else { '[' });
            return Ok(Some((kids, 0, l == "map")));
        }
        "string" => {
            let v = n.string_value();
            xdm::metered::ask_running(6 * v.len() + 2, XML_TO_JSON)?;
            out.push('"');
            if no_ns_attr(n, "escaped").and_then(|v| bool_lexical(&v)) == Some(true) {
                json_string_preserving(&v, out)?;
            } else {
                json_string(&v, out)?;
            }
            out.push('"');
        }
        "number" => {
            let t = n.string_value();
            let d = crate::funcs::cast_atomic(AtomicValue::string(t.trim_matches(|c| matches!(c, ' ' | '\t' | '\n' | '\r'))), "double")?;
            out.push_str(&d.string_value());
        }
        "boolean" => out.push_str(if bool_lexical(&n.string_value()) == Some(true) { "true" } else { "false" }),
        _ => out.push_str("null"),
    }
    Ok(None)
}

fn indent(json: &str) -> String {
    let c: Vec<char> = json.chars().collect();
    let mut out = String::new();
    let (mut depth, mut in_string, mut escape) = (0usize, false, false);
    let nl = |out: &mut String, d: usize| {
        out.push('\n');
        out.push_str(&"  ".repeat(d));
    };
    for i in 0..c.len() {
        let ch = c[i];
        if in_string {
            out.push(ch);
            if escape {
                escape = false;
            } else if ch == '\\' {
                escape = true;
            } else if ch == '"' {
                in_string = false;
            }
            continue;
        }
        match ch {
            '"' => {
                in_string = true;
                out.push(ch);
            }
            '{' | '[' => {
                out.push(ch);
                if !matches!(c.get(i + 1), Some('}' | ']')) {
                    depth += 1;
                    nl(&mut out, depth);
                }
            }
            '}' | ']' => {
                if i > 0 && matches!(c[i - 1], '{' | '[') {
                    out.push(ch);
                } else {
                    depth = depth.saturating_sub(1);
                    nl(&mut out, depth);
                    out.push(ch);
                }
            }
            ',' => {
                out.push(ch);
                nl(&mut out, depth);
            }
            ':' => out.push_str(": "),
            _ => out.push(ch),
        }
    }
    out
}

/// fn:xml-to-json (F&O 3.1 §17.5.4).
pub fn xml_to_json<'d>(node: &[Item<'d>], options: Option<&[Item<'d>]>) -> XdmResult<Seq<'d>> {
    let m = match options {
        None | Some([]) => None,
        Some([Item::Map(m)]) => Some(&**m),
        Some(_) => return Err(XdmError::new("XPTY0004", "fn:xml-to-json: the options are not a map")),
    };
    let ind = boolean_option(m, "indent", "fn:xml-to-json")?.unwrap_or(false);
    let n = match node {
        [] => return Ok(Vec::new()),
        [Item::Node(n)] => *n,
        [_] => return Err(fojs6("the input is not a document or element node")),
        _ => return Err(XdmError::new("XPTY0004", "fn:xml-to-json: more than one item")),
    };
    let root = match n.kind() {
        NodeKind::Element => {
            check(n, false, true)?;
            n
        }
        NodeKind::Document => {
            let els: Vec<_> = n.children().filter(|c| c.kind() == NodeKind::Element).collect();
            if els.len() != 1 || n.children().any(|c| c.kind() == NodeKind::Text) {
                return Err(fojs6("a document node must have exactly one element child and no text"));
            }
            check(els[0], false, true)?;
            els[0]
        }
        _ => return Err(fojs6("the input is not a document or element node")),
    };
    let mut out = String::new();
    write_json(root, &mut out)?;
    // the text copied into its item, indented first if asked
    xdm::metered::ask_running(if ind { 3 } else { 1 } * out.len(), "fn:xml-to-json")?;
    Ok(rt::string(&if ind { indent(&out) } else { out }))
}
