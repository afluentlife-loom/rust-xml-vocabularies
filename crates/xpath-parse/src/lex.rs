//! The two lexers of src/parser/lexer.lisp, ported: the base lexer
//! (DEFLEXER XPATH2-LEXER — the longest token at each position, the
//! first-declared rule at that length) and the fixup lexer
//! (MAKE-XPATH2-FIXUP-LEXER — the two-token lookahead that decides which
//! NCNames are keywords, operators, function names, kind tests or axes).
//!
//! A token is named by the keyword the Lisp lexer gives it, without the
//! colon (`lparen`, `ncname`, `/`, `star-or-multiply` …), so the rules
//! below read as theirs do. XPath 4.0's tokens are lexed as there and
//! refused where the 3.1 grammar has no rule for them (the parser's
//! REQUIRE-XPATH-40, under the generation this crate reads: 3.1).

use crate::{Generation, ParseError};
use xquery_parser::actions::{collapse_ws, decimal_value};
use xquery_parser::sx::Sx;

/// A token's value.
#[derive(Clone, Debug, PartialEq)]
pub enum V {
    None,
    /// An NCName, a string literal's value, a namespace prefix, a URI.
    Str(String),
    /// A lexical QName: (prefix, local).
    Q(String, String),
    /// A URIQualifiedName: (uri, local).
    U(String, String),
    /// A variable's name or a number, as the IR holds it.
    Sx(Sx),
    /// A string template's parts, in order (STRING-TEMPLATE-TOKEN-PARTS).
    Template(Vec<TemplatePart>),
}

/// One part of a string template: fixed text with its escapes undone, or a
/// variable part's source between its curly brackets.
#[derive(Clone, Debug, PartialEq)]
pub enum TemplatePart {
    Fixed(String),
    Enclosed(String),
}

/// STRING-TEMPLATE-ENCLOSED-END: the index of the `}' that closes the
/// variable part whose `{' is just before FROM, in the template opening at
/// START — a string literal skipped, curly brackets outside one counted, a
/// back-tick inside refused; and, as the lexer rule's regular expression
/// (STRING-TEMPLATE-RX) delimits a variable part whose brackets nest at
/// most three deep, a deeper one refused.
fn template_enclosed_end(s: &[char], from: usize, start: usize) -> Result<usize, ParseError> {
    let (mut depth, mut j) = (1, from);
    loop {
        let Some(&c) = s.get(j) else { return Err(err(start, "an unclosed `{' in a string template")) };
        match c {
            '"' | '\'' => match s[j + 1..].iter().position(|x| *x == c) {
                Some(k) => j += k + 2,
                None => return Err(err(start, "an unclosed string literal in a string template")),
            },
            '`' => return Err(err(start, "a string template within a variable part")),
            '{' => {
                depth += 1;
                if depth > 3 {
                    return Err(err(start, "a variable part this lexer cannot delimit"));
                }
                j += 1;
            }
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return Ok(j);
                }
                j += 1;
            }
            _ => j += 1,
        }
    }
}

/// STRING-TEMPLATE-TOKEN-PARTS: the string template opening at START, its
/// parts and the position after its closing back-tick
/// (spec:xpath-40#id-string-templates “String Templates”: StringTemplate
/// ::= "`" (StringTemplateFixedPart | StringTemplateVariablePart)* "`";
/// `{{', `}}' and two back-ticks escapes in the fixed part; `the token
/// ``[ … must be rejected as syntactically invalid').
fn string_template(s: &[char], start: usize) -> Result<(Vec<TemplatePart>, usize), ParseError> {
    let (mut parts, mut fixed, mut i) = (Vec::new(), String::new(), start + 1);
    loop {
        let Some(&c) = s.get(i) else { return Err(err(start, "no closing back-tick in a string template")) };
        let twice = s.get(i + 1) == Some(&c);
        match c {
            '`' | '{' | '}' if twice => {
                fixed.push(c);
                i += 2;
            }
            '`' => break,
            '{' => {
                let close = template_enclosed_end(s, i + 1, start)?;
                if !fixed.is_empty() {
                    parts.push(TemplatePart::Fixed(std::mem::take(&mut fixed)));
                }
                parts.push(TemplatePart::Enclosed(s[i + 1..close].iter().collect()));
                i = close + 1;
            }
            '}' => return Err(err(start, "a `}' that closes nothing in a string template")),
            _ => {
                fixed.push(c);
                i += 1;
            }
        }
    }
    if !fixed.is_empty() {
        parts.push(TemplatePart::Fixed(fixed));
    }
    let end = i + 1;
    if end == start + 2 && s.get(end) == Some(&'[') {
        return Err(err(start, "the reserved token ``["));
    }
    Ok((parts, end))
}

#[derive(Clone, Debug, PartialEq)]
pub struct Tok {
    pub t: &'static str,
    pub v: V,
    /// The character offset the token starts at.
    pub pos: usize,
}

fn err(pos: usize, msg: impl Into<String>) -> ParseError {
    ParseError::syntax(pos, msg)
}

/// XML S (XML-SPACE-P): space, tab, LF, CR.
pub fn xml_space(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\r')
}

/// XML 1.0 §2.3 [4] NameStartChar without the colon (Namespaces in XML
/// §3 [4]'s NCName), as src/vocab/xml-names.lisp transcribes it.
pub fn ncname_start(c: char) -> bool {
    matches!(c as u32,
        0x41..=0x5A | 0x5F | 0x61..=0x7A | 0xC0..=0xD6 | 0xD8..=0xF6 | 0xF8..=0x2FF | 0x370..=0x37D
        | 0x37F..=0x1FFF | 0x200C..=0x200D | 0x2070..=0x218F | 0x2C00..=0x2FEF | 0x3001..=0xD7FF
        | 0xF900..=0xFDCF | 0xFDF0..=0xFFFD | 0x10000..=0xEFFFF)
}

/// [4a] NameChar without the colon.
pub fn ncname_char(c: char) -> bool {
    ncname_start(c) || matches!(c as u32, 0x2D | 0x2E | 0x30..=0x39 | 0xB7 | 0x300..=0x36F | 0x203F..=0x2040)
}

/// SKIP-COMMENT: past the `(: … :)' at I (nesting), and the whitespace
/// after it.
fn skip_comment(s: &[char], pos: usize) -> Result<usize, ParseError> {
    let (mut depth, mut i) = (1, pos + 2);
    while depth > 0 && i < s.len() {
        if i + 1 < s.len() && s[i] == '(' && s[i + 1] == ':' {
            depth += 1;
            i += 2;
        } else if i + 1 < s.len() && s[i] == ':' && s[i + 1] == ')' {
            depth -= 1;
            i += 2;
        } else {
            i += 1;
        }
    }
    if depth > 0 {
        return Err(err(pos, format!("unterminated comment at position {pos}")));
    }
    while i < s.len() && xml_space(s[i]) {
        i += 1;
    }
    Ok(i)
}

/// The end of the NCName at I, or None.
fn ncname_end(s: &[char], i: usize) -> Option<usize> {
    if i < s.len() && ncname_start(s[i]) {
        let mut e = i + 1;
        while e < s.len() && ncname_char(s[e]) {
            e += 1;
        }
        Some(e)
    } else {
        None
    }
}

/// Digits ::= [0-9] ([0-9_]* [0-9])? at I: its end.
fn digits_end(s: &[char], i: usize) -> Option<usize> {
    if i < s.len() && s[i].is_ascii_digit() {
        let mut e = i + 1;
        let mut last = e;
        while e < s.len() && (s[e].is_ascii_digit() || s[e] == '_') {
            e += 1;
            if s[e - 1].is_ascii_digit() {
                last = e;
            }
        }
        Some(last)
    } else {
        None
    }
}

/// `Q{…}' at I, the URI between the braces (no brace inside): (uri text,
/// position after `}').
fn braced(s: &[char], i: usize) -> Option<(String, usize)> {
    if i + 1 < s.len() && s[i] == 'Q' && s[i + 1] == '{' {
        let mut j = i + 2;
        while j < s.len() && s[j] != '}' {
            if s[j] == '{' {
                return None;
            }
            j += 1;
        }
        (j < s.len()).then(|| (s[i + 2..j].iter().collect(), j + 1))
    } else {
        None
    }
}

/// `(NCName ":")? NCName' at I, the longest: (prefix, local, end).
fn opt_prefixed(s: &[char], i: usize) -> Option<(Option<String>, String, usize)> {
    let e = ncname_end(s, i)?;
    if e < s.len() && s[e] == ':' {
        if let Some(e2) = ncname_end(s, e + 1) {
            return Some((Some(s[i..e].iter().collect()), s[e + 1..e2].iter().collect(), e2));
        }
    }
    Some((None, s[i..e].iter().collect(), e))
}

/// The URIQualifiedName at I (`Q{U}L', or 4.0's `Q{U}P:L'): (normalized
/// URI, local, end). A prefix is URI-QUALIFIED-NAME-PREFIX's: refused but
/// under 4.0, and XPST0154 after `Q{}'; read, it is dropped, as the
/// engine's tokens drop it (only its QName literal keeps one) — cl
/// plan-0321.
fn uri_qualified(s: &[char], i: usize, gen: Generation) -> Result<Option<(String, String, usize)>, ParseError> {
    Ok(uri_qualified_parts(s, i, gen)?.map(|(uri, _, local, end)| (uri, local, end)))
}

/// %URI-QUALIFIED-PARTS: the URIQualifiedName at I as (normalized URI,
/// prefix, local, end), the prefix passed by URI-QUALIFIED-NAME-PREFIX.
fn uri_qualified_parts(s: &[char], i: usize, gen: Generation) -> Result<Option<(String, Option<String>, String, usize)>, ParseError> {
    let Some((uri, after)) = braced(s, i) else {
        return Ok(None);
    };
    let Some((prefix, local, end)) = opt_prefixed(s, after) else {
        return Ok(None);
    };
    let uri = collapse_ws(&uri);
    if let Some(p) = &prefix {
        if gen != Generation::Xpath40 {
            return Err(err(i, "a prefix in a URIQualifiedName is XPath 4.0 syntax, and the language version in force is not 4.0"));
        }
        if uri.is_empty() {
            return Err(ParseError::coded("XPST0154", i, format!("the URIQualifiedName Q{{}}{p}:… has a prefix and no namespace URI")));
        }
    }
    Ok(Some((uri, prefix, local, end)))
}

/// %REFUSE-UNDELIMITED-NUMBER: a numeric literal run into a name.
fn refuse_undelimited(s: &[char], end: usize) -> Result<(), ParseError> {
    if end < s.len() && ncname_start(s[end]) {
        return Err(err(end, "a numeric literal must be separated from the name that follows it"));
    }
    Ok(())
}

/// NUMERIC-LITERAL-DIGITS: TEXT with its underscores stripped, an
/// underscore refused but under 4.0 (cl plan-0325).
fn literal_digits(text: &str, pos: usize, gen: Generation) -> Result<String, ParseError> {
    if text.contains('_') {
        if gen != Generation::Xpath40 {
            return Err(err(pos, "an underscore in a numeric literal is XPath 4.0 syntax, and the language version in force is not 4.0"));
        }
        return Ok(text.replace('_', ""));
    }
    Ok(text.to_string())
}

/// RADIX-INTEGER-LITERAL-VALUE: the decimal digits of the integer DIGITS
/// (underscores stripped) denotes in RADIX, of any length.
fn radix_value(digits: &str, radix: u32) -> String {
    // little-endian limbs of 10^9
    let mut limbs: Vec<u64> = vec![0];
    for d in digits.chars().filter_map(|c| c.to_digit(radix)) {
        let mut carry = d as u64;
        for l in limbs.iter_mut() {
            let v = *l * radix as u64 + carry;
            *l = v % 1_000_000_000;
            carry = v / 1_000_000_000;
        }
        if carry > 0 {
            limbs.push(carry);
        }
    }
    let mut out = limbs.last().unwrap().to_string();
    for l in limbs.iter().rev().skip(1) {
        out.push_str(&format!("{l:09}"));
    }
    out
}

/// A numeric literal at I (a digit, or `.' then a digit): the token, or
/// None for a `.' that is not one.
fn number(s: &[char], i: usize, gen: Generation) -> Result<Option<(Tok, usize)>, ParseError> {
    // the hexadecimal and binary rules, each its own token, :radix-number
    // (a `0x' or `0b' with no digit is `0' run into a name, refused):
    // XPath 4.0's, read under 4.0 (cl plan-0325)
    if s[i] == '0' && i + 2 < s.len() && matches!(s[i + 1], 'x' | 'b') {
        let (radix, construct) = if s[i + 1] == 'x' { (16, "a hexadecimal integer literal (0x…)") } else { (2, "a binary integer literal (0b…)") };
        if s[i + 2].is_digit(radix) {
            let (mut e, mut last) = (i + 3, i + 3);
            while e < s.len() && (s[e].is_digit(radix) || s[e] == '_') {
                e += 1;
                if s[e - 1] != '_' {
                    last = e;
                }
            }
            refuse_undelimited(s, last)?;
            if gen != Generation::Xpath40 {
                return Err(err(i, format!("{construct} is XPath 4.0 syntax, and the language version in force is not 4.0")));
            }
            let digits: String = s[i + 2..last].iter().collect();
            return Ok(Some((Tok { t: "radix-number", v: V::Sx(Sx::Int(radix_value(&digits, radix))), pos: i }, last)));
        }
    }
    let mantissa = if s[i] == '.' {
        match digits_end(s, i + 1) {
            Some(e) => e,
            None => return Ok(None),
        }
    } else {
        let e1 = digits_end(s, i).expect("a digit");
        if e1 < s.len() && s[e1] == '.' {
            digits_end(s, e1 + 1).unwrap_or(e1 + 1)
        } else {
            e1
        }
    };
    // the double rule, with its exponent
    if mantissa < s.len() && matches!(s[mantissa], 'e' | 'E') {
        let mut j = mantissa + 1;
        if j < s.len() && matches!(s[j], '+' | '-') {
            j += 1;
        }
        if let Some(end) = digits_end(s, j) {
            refuse_undelimited(s, end)?;
            let text: String = s[i..end].iter().collect();
            let text = literal_digits(&text, i, gen)?;
            let v: f64 = text.parse().map_err(|_| err(i, format!("double {text}")))?;
            let n = if v.is_infinite() { Sx::Kw("+inf") } else { Sx::Dbl(v) };
            return Ok(Some((Tok { t: "number", v: V::Sx(n), pos: i }, end)));
        }
    }
    refuse_undelimited(s, mantissa)?;
    let text: String = s[i..mantissa].iter().collect();
    let text = literal_digits(&text, i, gen)?;
    let n = if text.contains('.') {
        decimal_value(&text)
    } else {
        let d = text.trim_start_matches('0');
        Sx::Int(if d.is_empty() { "0".into() } else { d.to_string() })
    };
    Ok(Some((Tok { t: "number", v: V::Sx(n), pos: i }, mantissa)))
}

/// A string literal at I: its value (doubled delimiters undone) and end;
/// None when it is not closed (no rule matches).
fn string_literal(s: &[char], i: usize) -> Option<(String, usize)> {
    let q = s[i];
    let mut out = String::new();
    let mut j = i + 1;
    loop {
        if j >= s.len() {
            return None;
        }
        if s[j] == q {
            if j + 1 < s.len() && s[j + 1] == q {
                out.push(q);
                j += 2;
                continue;
            }
            return Some((out, j + 1));
        }
        out.push(s[j]);
        j += 1;
    }
}

/// The base lexer's `*': a wildcard after these tokens, else ambiguous.
/// `{', `:=' and `:' begin an operand wherever XPath has them (an inline
/// function's body, `array {', a map's key and value, a let binding), so
/// a `*' there is the wildcard: cl plan-0211 (decision 317) added them to
/// the engine's list, where `function($x) { * }', `array { * }', `let $x
/// := *' and `map { 'k' : * }' had been XPST0003; mirrored by cl
/// plan-0219. `ncname :*' stays XPST0003: no rule takes a name, a `:'
/// and a wildcard.
const STAR_AFTER: &[&str] = &["@", "::", "(", "[", "{", ",", ":=", ":", "//", "/", "|", "+", "-", "=", "!=", "<", "<=", ">", ">=", "<<", ">>", "||", "!", "=>", "=!>", "->"];

/// XPATH2-LEXER over the whole text: every token, or XPST0003 where no
/// rule matches (the parser reads to the end, so a failure anywhere is
/// the parse's). GEN decides whether a URIQualifiedName may have a prefix.
///
/// The technique: spec:doc-rust-grammar#two-readers (implements) “Two readers check each other”.
pub fn base_tokens(s: &[char], gen: Generation) -> Result<Vec<Tok>, ParseError> {
    let mut out: Vec<Tok> = Vec::new();
    let mut i = 0;
    loop {
        while i < s.len() && xml_space(s[i]) {
            i += 1;
        }
        while i + 1 < s.len() && s[i] == '(' && s[i + 1] == ':' {
            i = skip_comment(s, i)?;
        }
        if i >= s.len() {
            return Ok(out);
        }
        let prev = out.last().map(|t| t.t);
        let (tok, end) = token_at(s, i, prev, gen)?;
        out.push(tok);
        i = end;
    }
}

fn punct(t: &'static str, i: usize, len: usize) -> Result<(Tok, usize), ParseError> {
    Ok((Tok { t, v: V::None, pos: i }, i + len))
}

fn next_is(s: &[char], i: usize, c: char) -> bool {
    i < s.len() && s[i] == c
}

fn token_at(s: &[char], i: usize, prev: Option<&'static str>, gen: Generation) -> Result<(Tok, usize), ParseError> {
    let c = s[i];
    let tok = |t: &'static str, v: V, end: usize| Ok((Tok { t, v, pos: i }, end));
    match c {
        '(' => punct("(", i, 1),
        ')' => punct(")", i, 1),
        '[' => punct("[", i, 1),
        ']' => punct("]", i, 1),
        '{' => punct("{", i, 1),
        '}' => punct("}", i, 1),
        '@' => punct("@", i, 1),
        // spec:xpath-40#id-arithmetic “Arithmetic Expressions”: `The
        // operator symbol × is a synonym of *' — always the multiplication
        // operator, never a wildcard; under 3.1 refused below (group 6)
        '×' if gen == Generation::Xpath40 => punct("multiply", i, 1),
        ',' => punct(",", i, 1),
        '?' => punct("?", i, 1),
        '.' if next_is(s, i + 1, '.') => punct("..", i, 2),
        '.' => match number(s, i, gen)? {
            Some(t) => Ok(t),
            None => punct(".", i, 1),
        },
        '0'..='9' => Ok(number(s, i, gen)?.expect("a digit begins a number")),
        '#' => {
            // XPath 4.0's QName literal, one token, its value the EQName's
            // (QUALIFIER . LOCAL): NIL, the prefix, (:uri U) or 4.0's (:uri U
            // P) — cl plan-0325. The grammar refuses it but under 4.0.
            if let Some((uri, prefix, local, end)) = uri_qualified_parts(s, i + 1, gen)? {
                let mut q = vec![Sx::Str(uri)];
                q.extend(prefix.map(Sx::Str));
                return tok("qname-literal", V::Sx(Sx::pair(Sx::form("uri", q), Sx::Str(local))), end);
            }
            if let Some((prefix, local, end)) = opt_prefixed(s, i + 1) {
                let q = prefix.map_or(Sx::Nil, Sx::Str);
                return tok("qname-literal", V::Sx(Sx::pair(q, Sx::Str(local))), end);
            }
            punct("#", i, 1)
        }
        ':' if next_is(s, i + 1, '=') => punct(":=", i, 2),
        ':' if next_is(s, i + 1, ':') => punct("::", i, 2),
        ':' => punct(":", i, 1),
        '$' => {
            if let Some((uri, local, end)) = uri_qualified(s, i + 1, gen)? {
                return tok("variable", V::Sx(Sx::Var(uri, local)), end);
            }
            match opt_prefixed(s, i + 1) {
                Some((Some(p), l, end)) => tok("variable", V::Sx(Sx::Str(format!("{p}:{l}"))), end),
                Some((None, l, end)) => tok("variable", V::Sx(Sx::Var(String::new(), l)), end),
                None => punct("$", i, 1),
            }
        }
        '"' | '\'' => match string_literal(s, i) {
            Some((v, end)) => tok("literal", V::Str(v), end),
            None => Err(err(i, format!("lexer failed at position {i}"))),
        },
        // a string template, under 4.0 alone (group 8)
        '`' if gen == Generation::Xpath40 => {
            let (parts, end) = string_template(s, i)?;
            tok("string-template", V::Template(parts), end)
        }
        '`' => Err(err(i, "a string template is XPath 4.0 syntax, and the language version in force is not 4.0")),
        '/' if next_is(s, i + 1, '/') => punct("//", i, 2),
        '/' => punct("/", i, 1),
        '|' if next_is(s, i + 1, '|') => punct("||", i, 2),
        '|' => punct("|", i, 1),
        '×' | '÷' => Err(err(i, format!("the sign {c} is XPath 4.0 syntax, and the language version in force is not 4.0"))),
        '=' if next_is(s, i + 1, '!') && next_is(s, i + 2, '>') => punct("=!>", i, 3),
        '=' if next_is(s, i + 1, '?') && next_is(s, i + 2, '>') => punct("=?>", i, 3),
        '=' if next_is(s, i + 1, '>') => punct("=>", i, 2),
        '=' => punct("=", i, 1),
        '-' if next_is(s, i + 1, '>') => punct("->", i, 2),
        '-' => punct("-", i, 1),
        '!' if next_is(s, i + 1, '=') => punct("!=", i, 2),
        '!' => punct("!", i, 1),
        '<' if next_is(s, i + 1, '<') => punct("<<", i, 2),
        '<' if next_is(s, i + 1, '=') => punct("<=", i, 2),
        '<' => punct("<", i, 1),
        '>' if next_is(s, i + 1, '>') => punct(">>", i, 2),
        '>' if next_is(s, i + 1, '=') => punct(">=", i, 2),
        '>' => punct(">", i, 1),
        '+' => punct("+", i, 1),
        '*' => {
            if next_is(s, i + 1, ':') {
                if let Some(e) = ncname_end(s, i + 2) {
                    return tok("wildcard-local", V::Str(s[i + 2..e].iter().collect()), e);
                }
            }
            match prev {
                Some(p) if STAR_AFTER.contains(&p) => punct("star", i, 1),
                _ => punct("star-or-multiply", i, 1),
            }
        }
        _ if ncname_start(c) => {
            if c == 'Q' && next_is(s, i + 1, '{') {
                if let Some((uri, after)) = braced(s, i) {
                    if next_is(s, after, '*') {
                        return tok("uri-namespace", V::Str(collapse_ws(&uri)), after + 1);
                    }
                }
                if let Some((uri, local, end)) = uri_qualified(s, i, gen)? {
                    return tok("uri-qualified-name", V::U(uri, local), end);
                }
            }
            let e = ncname_end(s, i).unwrap();
            let name: String = s[i..e].iter().collect();
            if next_is(s, e, ':') {
                if next_is(s, e + 1, '*') {
                    return tok("ns-name", V::Str(name), e + 2);
                }
                if let Some(e2) = ncname_end(s, e + 1) {
                    return tok("qname", V::Q(name, s[e + 1..e2].iter().collect()), e2);
                }
            }
            tok("ncname", V::Str(name), e)
        }
        _ => Err(err(i, format!("lexer failed at position {i}"))),
    }
}

// ---------------------------------------------------------------------
// the fixup lexer

const AXES: &[&str] =
    &["child", "descendant", "descendant-or-self", "parent", "ancestor", "ancestor-or-self", "following", "following-sibling", "preceding", "preceding-sibling", "self", "attribute", "namespace"];

/// *OPERATOR-PRECEDING-TOKENS*. `Q{u}a' and `Q{u}*' end an operand as a
/// QName and `p:*' do (cl plan-0222 B5: `Q{u}a div 2' was XPST0003).
const OPERATOR_PRECEDING: &[&str] =
    &[")", "]", "}", ".", "..", "star", "number", "radix-number", "literal", "qname-literal", "variable", "ncname", "qname", "ns-name", "uri-qualified-name", "uri-namespace", "wildcard-local", "cl-qualified"];

/// The binary operator keywords, each its own token name.
const OPERATOR_KEYWORDS: &[&str] = &["and", "or", "div", "mod", "idiv", "eq", "ne", "lt", "le", "gt", "ge", "is", "to", "union", "intersect", "except"];

/// +OPERATOR-KEYWORDS-40+: the binary operator keywords XPath 4.0 adds,
/// each with the token it lexes to after an operand under 4.0 (cl
/// plan-0366, decision 609). Under 3.1 each stays the NCName it was, which
/// no rule accepts after an operand.
const OPERATOR_KEYWORDS_40: &[(&str, &str)] = &[
    // spec:xpath-40#id-node-comparisons “GNode Comparisons”: `Operators
    // precedes and follows are introduced as synonyms for operators << and
    // >>' — the tokens of `<<' and `>>'; `is-not', `precedes-or-is' and
    // `follows-or-is' are terminals of their own (group 2)
    ("precedes", "<<"),
    ("follows", ">>"),
    ("is-not", "is-not"),
    ("precedes-or-is", "precedes-or-is"),
    ("follows-or-is", "follows-or-is"),
    ("otherwise", "otherwise"),
];

/// The keywords that continue an expression (CONTINUATION-KEYWORD-P's).
const CONTINUATION_KEYWORDS: &[&str] = &["instance", "treat", "castable", "cast", "return", "satisfies", "in", "as", "of", "then", "else"];

/// +TWO-TOKEN-KEYWORDS+
const TWO_TOKEN_KEYWORDS: &[(&str, &str)] = &[("instance", "of"), ("treat", "as"), ("cast", "as"), ("castable", "as")];

/// +OPERAND-OPENING-TOKENS+
const OPERAND_OPENING: &[&str] = &[
    "=",
    "!=",
    "<",
    "<=",
    ">",
    ">=",
    "-",
    "<<",
    ">>",
    "|",
    "||",
    "!",
    "=>",
    "->",
    "=!>",
    ":=",
    ":",
    "$",
    "and",
    "or",
    "div",
    "mod",
    "idiv",
    "eq",
    "ne",
    "lt",
    "le",
    "gt",
    "ge",
    "is",
    "to",
    "union",
    "intersect",
    "except",
    "is-not",
    "precedes-or-is",
    "follows-or-is",
    "otherwise",
    "return",
    "then",
    "else",
    "in",
    "satisfies",
];

/// +OPERAND-CLOSING-TOKENS+ (NIL, the end, is None).
const OPERAND_CLOSING: &[&str] = &[")", "]", "}", ",", "#", "=", "!=", "<", "<=", ">", ">=", "<<", ">>", "|", "||", "!", "=>", "->", "=!>", ":=", ":"];

/// +OR-SELF-AXES+: the four axes XPath 4.0 adds, each (AXIS BASE
/// REVERSE): the 3.1 axis it extends with the origin, and whether a
/// predicate on it counts in reverse document order.
pub const OR_SELF_AXES: &[(&str, &str, bool)] = &[
    ("following-or-self", "following", false),
    ("following-sibling-or-self", "following-sibling", false),
    ("preceding-or-self", "preceding", true),
    ("preceding-sibling-or-self", "preceding-sibling", true),
];

/// AXIS-NAME-40-P: under 4.0 `item' (cl plan-0321) and the four -or-self
/// axes are axis names, compared as written (cl plan-0351, 788b7e94: XPath
/// 4.0 spec:xpath-40#id-terminology “Terminology”, `XPath 4.0 is a case-sensitive language. Keywords
/// in XPath 4.0 use lower-case characters'), so `FOLLOWING-OR-SELF::a' is the
/// CL-qualified name `ITEM::a' is (cl plan-0364).
pub fn axis_name_40(name: &str, gen: Generation) -> bool {
    gen == Generation::Xpath40 && (name == "item" || or_self_axis(name).is_some())
}

/// The -or-self axis NAME spells, as written (lower case).
pub fn or_self_axis(name: &str) -> Option<&'static (&'static str, &'static str, bool)> {
    OR_SELF_AXES.iter().find(|(a, ..)| *a == name)
}

/// +XPATH-RESERVED-FUNCTION-NAMES+: XPath 3.1 §A.3's.
const RESERVED_FUNCTION_NAMES: &[&str] = &[
    "array",
    "attribute",
    "comment",
    "document-node",
    "element",
    "empty-sequence",
    "function",
    "if",
    "item",
    "map",
    "namespace-node",
    "node",
    "processing-instruction",
    "schema-attribute",
    "schema-element",
    "switch",
    "text",
    "typeswitch",
];

/// +XPATH-40-RESERVED-FUNCTION-NAMES+: the XPath 4.0 draft's (its
/// #id-reserved-fn-names), in its order — A.3's less `empty-sequence',
/// with xnode, enum, fn, jnode, record and type.
const RESERVED_FUNCTION_NAMES_40: &[&str] = &[
    "attribute",
    "comment",
    "document-node",
    "element",
    "namespace-node",
    "node",
    "processing-instruction",
    "schema-attribute",
    "schema-element",
    "text",
    "xnode",
    "array",
    "enum",
    "fn",
    "function",
    "if",
    "item",
    "jnode",
    "map",
    "record",
    "switch",
    "type",
    "typeswitch",
];

/// XPATH-RESERVED-FUNCTION-NAMES: the unprefixed names no function call or
/// NamedFunctionRef may have under GEN, which the `#' rule and the `('
/// rule both read (cl plan-0230 B7: under 4.0 `fn#0' refused,
/// `empty-sequence#0' read).
pub fn reserved_function_names(gen: Generation) -> &'static [&'static str] {
    match gen {
        Generation::Xpath31 => RESERVED_FUNCTION_NAMES,
        Generation::Xpath40 => RESERVED_FUNCTION_NAMES_40,
    }
}

/// The NCNames that are kind tests (or item(), empty-sequence()) before `('.
const KIND_NAMES: &[&str] =
    &["node", "text", "comment", "processing-instruction", "document-node", "element", "attribute", "schema-element", "schema-attribute", "namespace-node", "empty-sequence", "item"];

/// The tokens after which the fixup lexer's `*' is a wildcard.
const STAR_LIST: &[&str] = &[
    "@",
    "::",
    "(",
    "[",
    ",",
    "div",
    "mod",
    "idiv",
    "and",
    "or",
    "multiply",
    "/",
    "//",
    "|",
    "+",
    "-",
    "=",
    "!=",
    "<",
    "<=",
    ">",
    ">=",
    "eq",
    "ne",
    "lt",
    "le",
    "gt",
    "ge",
    "is",
    "<<",
    ">>",
    "is-not",
    "precedes-or-is",
    "follows-or-is",
    "otherwise",
    "intersect",
    "except",
    "union",
    "return",
    "then",
    "else",
    "in",
    "satisfies",
    "to",
    "some",
    "every",
    "for",
    "let",
    "if",
    "cast",
    "castable",
    "treat",
    "instance-of",
    "as",
];

/// A keyword's token name: the IR's own spelling, interned.
fn keyword(name: &str) -> &'static str {
    xquery_parser::sx::leak(name)
}

fn name_of(t: &Tok) -> Option<&str> {
    match &t.v {
        V::Str(s) if t.t == "ncname" => Some(s),
        _ => None,
    }
}

/// CONTINUATION-KEYWORD-P, OCCURRENCE whether PREV, a `+', `*' or `?', was
/// emitted where an ItemType ended ([`ItemTypeState`]). Never where a
/// type's EQName must stand, after `as' or `instance of' (cl plan-0222
/// B2: `$x instance of return?'). After `+', `*' or `?' only when that
/// token is an occurrence indicator, and elsewhere a name — XPath 4.0 A.4
/// reserves none of these: `1 + return()', `$m?return(1)', `(1) +
/// return(1)', `a * return(1)' are calls, `$y treat as item()+ return (1)'
/// the keyword. Until cl plan-0368 (decision 615) the token before the
/// `+', `*' or `?' decided it (plan-0222's second token of look-back), and
/// after `)' or a name the name was the keyword (cl plan-0351's class D).
fn continuation_keyword(name: &str, next: Option<&Tok>, prev: Option<&str>, occurrence: bool) -> bool {
    if matches!(prev, Some("as" | "instance-of")) {
        return false;
    }
    if let Some((_, second)) = TWO_TOKEN_KEYWORDS.iter().find(|(f, _)| *f == name) {
        return next.and_then(name_of) == Some(*second);
    }
    if prev.is_some_and(|p| OPERAND_OPENING.contains(&p)) {
        return false;
    }
    if matches!(prev, Some("+" | "multiply" | "?")) && !occurrence {
        return false;
    }
    match next {
        None => false,
        Some(n) => !OPERAND_CLOSING.contains(&n.t),
    }
}

/// CLAUSE-KEYWORD-OPENS-P: `for', `let', `some', `every' open their
/// expression only before `$' (`for' also before 4.0's `member', `key',
/// `value'), `if' only before `('; before anything else each is a name —
/// `let()' a call, `for#0' a reference, `if * 2' a NameTest (cl plan-0222
/// B1).
fn clause_keyword_opens(name: &str, next: Option<&Tok>) -> bool {
    if name == "if" {
        return next.is_some_and(|t| t.t == "(");
    }
    next.is_some_and(|t| matches!(t.t, "variable" | "$")) || (name == "for" && next.and_then(name_of).is_some_and(|n| matches!(n, "member" | "key" | "value")))
}

/// COMPUTED-CONSTRUCTOR-KEYWORD: the keyword token a computed node
/// constructor's NAME opens before the token NEXT, if any — text, comment
/// and document before `{' only (their EnclosedExpr), element, attribute,
/// namespace and processing-instruction before `{' or a QName literal
/// (CompNodeName, CompNodeNCName).
fn computed_constructor_keyword(name: &str, next: Option<&str>) -> Option<&'static str> {
    let k = match name {
        "text" => "text-kw",
        "comment" => "comment-kw",
        // the other five (cl plan-0325)
        "document" => "document-kw",
        "element" => "element-kw",
        "attribute" => "attribute-kw",
        "namespace" => "namespace-kw",
        "processing-instruction" => "pi-kw",
        _ => return None,
    };
    match next {
        Some("{") => Some(k),
        Some("qname-literal") if !matches!(k, "text-kw" | "comment-kw" | "document-kw") => Some(k),
        _ => None,
    }
}

/// ITEM-TYPE-STATE: the state of the ItemType the fixup lexer has read —
/// None, no type; Expect, an ItemType must begin (after `as' or `instance
/// of', whose grammar continues with a SequenceType or a SingleType);
/// Depth(n), inside the type's parentheses at depth n (0, a type keyword
/// waiting for its `('); Ended, the ItemType ended at the token just
/// emitted — an EQName, or the `)' that closes its parentheses. XPath 4.0
/// A.1.2 xgc:occurrence-indicators: `Any occurrence of '+' and '*', as well
/// as '?', following a sequence type is assumed to be an occurrence
/// indicator', so a `+', `*' or `?' emitted in the state Ended is one, and
/// any other is a binary operator or a lookup (spec:xpath-40#id-lookup
/// “Lookup Expressions”). Inside the parentheses nothing is an expression,
/// so an `as' there does not restart the state; after them a function
/// test's own `as' does. src/parser's fixup lexer's (cl plan-0361, decision
/// 591), here since cl plan-0368 (decision 615).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ItemTypeState {
    None,
    Expect,
    Depth(u32),
    Ended,
}

/// ITEM-TYPE-STATE (the function): the state after TOKEN, NEXT the token
/// after it, from STATE, the state before.
fn item_type_state(state: ItemTypeState, token: &str, next: Option<&str>) -> ItemTypeState {
    use ItemTypeState::*;
    match state {
        Depth(n) => match token {
            "(" => Depth(n + 1),
            ")" if n <= 1 => Ended,
            ")" => Depth(n - 1),
            _ => state,
        },
        _ if matches!(token, "as" | "instance-of") => Expect,
        Expect if token == "(" => Depth(1),
        Expect if next == Some("(") => Depth(0),
        Expect => Ended,
        _ => None,
    }
}

/// MAKE-XPATH2-FIXUP-LEXER over the base tokens: each token's rules tried
/// in their order, again and again until none applies, as its
/// `(loop while (cond …))' does. PREV is the last token out
/// (DEFINE-FIXUP-LEXER's PREV-TOKEN-NAME); ITEM_TYPE the state of the
/// ItemType read before A, and OCCURRENCE whether PREV, a `+', `*' or `?',
/// was emitted where an ItemType ended, so is an occurrence indicator —
/// which a continuation keyword or an operator may follow — and no binary
/// operator or lookup (cl plan-0361's ITEM-TYPE-STATE and
/// OCCURRENCE-INDICATOR-P; until cl plan-0368 PREV2, the token before PREV,
/// guessed it). GEN chooses the reserved function names.
pub fn fixup(base: Vec<Tok>, gen: Generation) -> Vec<Tok> {
    let reserved = reserved_function_names(gen);
    let mut rest: std::collections::VecDeque<Tok> = base.into();
    let mut out: Vec<Tok> = Vec::new();
    let mut item_type = ItemTypeState::None;
    let mut occurrence = false;
    while let Some(mut a) = rest.pop_front() {
        let prev: Option<&'static str> = out.last().map(|t| t.t);
        // an operand ended at PREV: a token that ends one, or an
        // occurrence indicator, which ends its SequenceType (`$x instance
        // of xs:integer+ and $y'; cl plan-0361's class F)
        let ended = prev.is_some_and(|p| OPERATOR_PRECEDING.contains(&p)) || occurrence;
        loop {
            let b_t = rest.front().map(|t| t.t);
            let c_t = rest.get(1).map(|t| t.t);
            let a_name = name_of(&a).map(str::to_string);
            // keyword argument names and method names (XPath 4.0): tokens
            // no 3.1 rule reads
            if matches!(a.t, "ncname" | "qname" | "uri-qualified-name") && b_t == Some(":=") && matches!(prev, Some("(" | ",")) {
                a.t = "keyword-name";
                continue;
            }
            if a.t == "ncname" && b_t == Some("(") && prev == Some("=?>") {
                a.t = "method-name";
                continue;
            }
            // an arrow's target: after `=>' or `=!>' an NCName before `('
            // names the function the arrow calls — under 3.1 any name (its
            // reserved names constrain FunctionCall, not the arrow), under
            // 4.0 any but the generation's reserved names, which fall
            // through to the rules below (cl plan-0309's rule; cl
            // plan-0325)
            if a.t == "ncname" && b_t == Some("(") && matches!(prev, Some("=>" | "=!>")) && !(gen == Generation::Xpath40 && a_name.as_deref().is_some_and(|n| reserved.contains(&n))) {
                a.t = "function-name";
                continue;
            }
            if let Some(n) = &a_name {
                // NCName :: NCName, the first no axis: CL package::symbol.
                // Under 4.0 `item' is an axis too (AXIS-NAME-40-P; cl
                // plan-0321), so `item::a' is a step
                if b_t == Some("::") && c_t == Some("ncname") && !AXES.iter().any(|x| x.eq_ignore_ascii_case(n)) && !axis_name_40(n, gen) {
                    rest.pop_front();
                    let c = rest.pop_front().unwrap();
                    let local = match c.v {
                        V::Str(s) => s,
                        _ => unreachable!(),
                    };
                    a = Tok { t: "cl-qualified", v: V::Q(n.clone(), local), pos: a.pos };
                    continue;
                }
                if b_t == Some("::") {
                    a.t = "axis-name";
                    continue;
                }
                // XPath 4.0's `but with' (group 9): the NCName `but' before
                // the NCName `with', after an operand and under 4.0 alone,
                // is one token, as `instance of' is one; anywhere else each
                // stays the name it was (`$e/but/with' two steps)
                if gen == Generation::Xpath40 && n == "but" && rest.front().and_then(name_of) == Some("with") && ended {
                    rest.pop_front();
                    a.t = "but-with";
                    continue;
                }
                if gen == Generation::Xpath40 && ended {
                    if let Some((_, t)) = OPERATOR_KEYWORDS_40.iter().find(|(k, _)| *k == n.as_str()) {
                        a.t = t;
                        continue;
                    }
                }
                if OPERATOR_KEYWORDS.contains(&n.as_str()) && ended {
                    a.t = keyword(n);
                    continue;
                }
                if !matches!(prev, None | Some("/" | "//" | "@" | "::" | "(" | "[" | "{" | ",")) && CONTINUATION_KEYWORDS.contains(&n.as_str()) && continuation_keyword(n, rest.front(), prev, occurrence) {
                    a.t = keyword(n);
                    continue;
                }
            }
            if a.t == "instance" && rest.front().and_then(name_of) == Some("of") {
                rest.pop_front();
                a.t = "instance-of";
                continue;
            }
            if let Some(n) = &a_name {
                // after `?' an NCName before `(' is a lookup key and a
                // dynamic call, never a kind test, constructor or reserved
                // name (cl plan-0222 B6: `$m?element()', `$m?map(1)')
                if b_t == Some("(") && prev == Some("?") {
                    a.t = "function-name";
                    continue;
                }
                if b_t == Some("#") && reserved.contains(&n.as_str()) {
                    a.t = "reserved-function-name";
                    continue;
                }
                if b_t == Some("(") && KIND_NAMES.contains(&n.as_str()) {
                    a.t = keyword(n);
                    continue;
                }
                if ["for", "let", "some", "every", "if"].contains(&n.as_str())
                    && !(matches!(n.as_str(), "some" | "every") && matches!(b_t, Some("(" | "#")))
                    && clause_keyword_opens(n, rest.front())
                    && prev != Some("?")
                    && !prev.is_some_and(|p| OPERATOR_PRECEDING.contains(&p))
                {
                    a.t = keyword(n);
                    continue;
                }
                // XPath 4.0's keywords before `(' (A.4 reserves the names
                // under 4.0 only): `fn' the inline function's (before `{'
                // too, the focus function's, refused), `enum', `record',
                // `jnode', `xnode' the types' (cl plan-0321)
                if gen == Generation::Xpath40 && n == "fn" && matches!(b_t, Some("(" | "{")) {
                    a.t = "function-kw";
                    continue;
                }
                if gen == Generation::Xpath40 && n == "enum" && b_t == Some("(") {
                    a.t = "enum-kw";
                    continue;
                }
                if gen == Generation::Xpath40 && n == "record" && b_t == Some("(") {
                    a.t = "record-kw";
                    continue;
                }
                if gen == Generation::Xpath40 && n == "jnode" && b_t == Some("(") {
                    a.t = "jnode-kw";
                    continue;
                }
                if gen == Generation::Xpath40 && n == "xnode" && b_t == Some("(") {
                    a.t = "xnode-kw";
                    continue;
                }
                if n == "function" && b_t == Some("{") {
                    a.t = "function-kw";
                    continue;
                }
                if n == "map" && matches!(b_t, Some("{" | "(")) {
                    a.t = "map-kw";
                    continue;
                }
                if n == "array" && matches!(b_t, Some("{" | "(")) {
                    a.t = "array-kw";
                    continue;
                }
                // XPath 4.0's computed node constructors
                // (COMPUTED-CONSTRUCTOR-KEYWORD) wherever an operand can
                // start — not after `@', `::' or a lookup's `?', where a
                // name stands, nor after `as' or `instance of', where a
                // type's EQName does, nor after an operand. The grammar
                // refuses them but under 4.0 (cl plan-0230 N1: text and
                // comment; cl plan-0325: the other five).
                if !matches!(prev, Some("@" | "::" | "?" | "as" | "instance-of")) && !prev.is_some_and(|p| OPERATOR_PRECEDING.contains(&p)) {
                    if let Some(k) = computed_constructor_keyword(n, b_t) {
                        a.t = k;
                        continue;
                    }
                }
                if n == "function" && b_t == Some("(") {
                    a.t = "function-kw";
                    continue;
                }
                // what reaches here of the generation's reserved names
                // before `(' is no call: `switch', `typeswitch', `if' after
                // an operand, and under 4.0 `type' (cl plan-0230 B7; `fn',
                // `enum', `record', `jnode', `xnode' are keywords above
                // since cl plan-0321)
                if reserved.contains(&n.as_str()) && b_t == Some("(") {
                    a.t = "reserved-function-name";
                    continue;
                }
                if b_t == Some("(") {
                    a.t = "function-name";
                    continue;
                }
            }
            if matches!(a.t, "qname" | "uri-qualified-name") && b_t == Some("(") {
                a.t = "function-name";
                continue;
            }
            // after an occurrence indicator (A, a `+', `*' or `?' where an
            // ItemType ended) the operand ended, and `*' is multiply: `$x
            // instance of item()+ * 2', `cast as xs:integer? * 2'; after any
            // other `?', a lookup's, `*' is the KeySpecifier wildcard, which
            // ends the operand as a name does: `?* div 2', `$m?* * 2'. Until
            // cl plan-0368 every `*' after `?' was multiply, and an operator
            // keyword after it a name (cl plan-0351's class E)
            if matches!(b_t, Some("star-or-multiply" | "star")) && item_type == ItemTypeState::Ended && matches!(a.t, "+" | "multiply" | "?") {
                rest.front_mut().unwrap().t = "multiply";
                continue;
            }
            if a.t == "?" && b_t == Some("star-or-multiply") {
                rest.front_mut().unwrap().t = "star";
                continue;
            }
            if b_t == Some("star-or-multiply") {
                let b = rest.front_mut().unwrap();
                b.t = if STAR_LIST.contains(&a.t) { "star" } else { "multiply" };
                continue;
            }
            if a.t == "star-or-multiply" {
                a.t = "star";
                continue;
            }
            break;
        }
        occurrence = item_type == ItemTypeState::Ended && matches!(a.t, "+" | "multiply" | "?");
        item_type = item_type_state(item_type, a.t, rest.front().map(|t| t.t));
        out.push(a);
    }
    out
}
