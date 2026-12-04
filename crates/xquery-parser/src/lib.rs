//! The front end (plan-0030): XQuery 3.1 and XPath 3.1 text read by a
//! parser GENERATED from the CL engine's grammar JSON, into the IR the CL
//! engine builds, so the export's IR is the oracle node by node.
//!
//! - [`gen`]: the generator, xquery-grammar-31.json to [`grammar31`];
//! - [`grammar31`]: the generated productions (do not edit);
//! - [`grammar40`]: XQuery 4.0's, generated from xquery-grammar-40.json
//!   with one key per name shared with grammar31's (cl plan-0353);
//! - [`grammar_xpath40`]: the XPath mode's 4.0 table, the XPath 3.1 REC's
//!   and the XPath 4.0 draft's grammars keyed as grammar40's (cl plan-0360);
//! - [`peg`]: peg.lisp's interpreter of them;
//! - [`notes`]: notes.lisp's named grammar notes and the overrides;
//! - [`actions`] and [`prolog`]: actions.lisp, the parse tree to the IR
//!   ([`sx`]);
//! - [`write`]: the exporter's IR->JSON, so a parse is compared with the
//!   export node by node;
//! - [`json`]: the wire's JSON, read and written member order kept.
//!
//! A crate of its own since plan-0032 S1; xpath-ir re-exports it as
//! `xpath_ir::parse` and holds the parity check against the export.

pub mod actions;
pub mod categories;
pub mod gen;
pub mod grammar31;
pub mod grammar40;
pub mod grammar_xpath40;
pub mod json;
pub mod notes;
pub mod peg;
pub mod prolog;
pub mod sx;
pub mod write;
pub mod xqueryx;

use peg::{Mode, Node, Peg, SyntaxError};
use std::rc::Rc;

/// Recognise TEXT, as it is, against the production named START: the
/// parse tree, or XPST0003 with where and what was expected.
pub fn recognize(text: &str, start: &str, mode: Mode) -> Result<Rc<Node>, SyntaxError> {
    let chars: Vec<char> = text.chars().collect();
    let prod = peg::production_index(start).unwrap_or_else(|| panic!("no production named {start}"));
    Peg::new(&chars, mode).parse(prod)
}

pub use actions::ReadError;
/// The kernel's host, for the parser's callers (cl plan-0559).
pub use xdm::host;

/// What a reading is asked: the language, the XML version line ends and
/// character references are read by, and whether the 4.0 rules apply
/// (CK:*LANGUAGE-VERSION* :4.0; XQuery under them reads XQuery 4.0's grammar,
/// [`grammar40`] composed over [`grammar31`] — cl plan-0353 — and XPath the
/// XPath 4.0 draft's composed over the XPath 3.1 REC's, [`grammar_xpath40`]
/// — cl plan-0360):
/// under them, as under XML 1.1, a raw C0 or C1 control in XQuery text is
/// XPST0003 ([`notes::query_text_char`], cl plan-0335), and a raw C0
/// control in XPath text stands (cl plan-0338); and the draft's Axis is
/// read, as is an XQuery module's that declares version "4.0" whatever v40
/// says (cl plan-0347).
#[derive(Clone, Copy, Debug)]
pub struct ReadOptions {
    pub mode: Mode,
    pub xml11: bool,
    pub v40: bool,
    /// cl plan-0573: the XQuery Update Facility is on (an update export's
    /// text, CL's EXTENSION-LOADED-P :xquery-update): every function test
    /// carries `:updating-admits', what its updating function assertion
    /// admits (XQUF 3.0 §2.3.2; CL's ANNOTATED-FUNCTION-TEST).
    pub update: bool,
}

/// XQuery 3.1 §A.2.3 (reader.lisp NORMALIZE-LINE-BREAKS): CR LF and a lone
/// CR become LF; under XML 1.1 also CR NEL, NEL and LINE SEPARATOR.
pub fn normalize_line_breaks(text: &str, xml11: bool) -> String {
    let is_break = |c: char| c == '\r' || (xml11 && (c == '\u{85}' || c == '\u{2028}'));
    if !text.chars().any(is_break) {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len());
    let mut previous = None;
    for c in text.chars() {
        let dropped = previous == Some('\r') && (c == '\n' || (xml11 && c == '\u{85}'));
        if !dropped {
            out.push(if is_break(c) { '\n' } else { c });
        }
        previous = Some(c);
    }
    out
}

/// A text read to the CL engine's IR: XQuery as PARSE-XQUERY reads it
/// (line breaks normalized, start [1] Module; the second value the
/// prolog's namespace bindings), XPath in XPath mode (start [39] Expr,
/// nothing normalized).
pub fn read(text: &str, opts: ReadOptions) -> Result<(sx::Sx, Vec<(String, String)>), ReadError> {
    // The descent is as deep as the precedence ladder times the nesting
    // (some twenty productions a level, two frames each), so it runs on a
    // thread whose stack is sized for it rather than on the caller's: a
    // test thread's 2 MB overflows on QT3's deeper queries in a debug build.
    on_stack(STACK, || read_here(text, opts)).expect("the parser does not panic")
}

/// reader.lisp DECLARED-VERSION-OF-TEXT: does TEXT begin with a [2]
/// VersionDecl whose version is "4.0" (DECLARED-LANGUAGE-VERSION)? Asked
/// before the parse, since the declaration names the generation the rest
/// is read by, and VersionDecl has one right-hand side in both grammars, so
/// reading it alone commits to nothing; a text with no `version' in it is
/// answered without a parse.
fn declares_version_40(chars: &[char]) -> bool {
    if !chars.windows(7).any(|w| w.iter().copied().eq("version".chars())) {
        return false;
    }
    let mut peg = Peg::new(chars, Mode::XQuery);
    let mut kids = Vec::new();
    if peg.match_production(grammar31::p::VersionDecl, 0, &mut kids).is_none() {
        return false;
    }
    let Some(peg::Kid::N(decl)) = kids.first() else { return false };
    let r = actions::Reader::new(chars, Mode::XQuery);
    if !r.tokens_of(decl).iter().any(|t| t == "version") {
        return false;
    }
    decl.child(grammar31::p::StringLiteral)
        .and_then(|s| r.string_literal_value(r.text(s).trim_matches(notes::is_xml_space)).ok())
        .is_some_and(|v| v == "4.0")
}

/// The parser thread's stack.
pub const STACK: usize = 256 << 20;

/// F run with BYTES of stack by the host's recursion strategy
/// (xdm::host::deep; cl plan-0559): natively on a thread of its own,
/// joined, its panic the Err — or, where the target has no threads
/// (wasm32-wasip1: WASI preview 1 has none, and `std::thread::Builder::spawn'
/// fails there; wasm32-unknown-unknown, a page), here on the caller's stack,
/// which the workspace's .cargo/config.toml sizes for those targets (cl
/// plan-0234: until then every parse, XSLT compile and xpath-ffi evaluation
/// aborted at run time on wasm32-wasip1, which no build showed; a panic
/// aborts there, so the Err is never made). The host answering here
/// answers on that thread too. Every kernel crate that wants a
/// parser-sized stack runs through this one door.
pub fn on_stack<T: Send>(bytes: usize, f: impl FnOnce() -> T + Send) -> std::thread::Result<T> {
    xdm::host::deep("", bytes, |_| f())
}

/// [`read`] on the caller's stack.
pub fn read_here(text: &str, opts: ReadOptions) -> Result<(sx::Sx, Vec<(String, String)>), ReadError> {
    let text = if opts.mode == Mode::XQuery { normalize_line_breaks(text, opts.xml11) } else { text.to_string() };
    let chars: Vec<char> = text.chars().collect();
    // a module that declares version "4.0" is read under 4.0 whatever the
    // host's generation (reader.lisp PARSE-XQUERY, DECLARED-VERSION-OF-TEXT)
    let v40 = opts.v40 || (opts.mode == Mode::XQuery && declares_version_40(&chars));
    // REFUSE-RAW-NON-CHAR: a character query text may not hold raw is
    // refused before the grammar reads (cl plan-0246; this reader's XQuery
    // since cl plan-0335), under the generation just chosen, as
    // PARSE-XQUERY binds it before it asks (since cl plan-0355, decision
    // 581: until then a declared 4.0 read a raw C1 control as 3.1 does).
    // XPath text, which has no references, is asked without them
    // (FN::REFUSE-RAW-XPATH-NON-CHAR; since cl plan-0338): a non-Char of the
    // version in use, its controls kept (decision 497).
    let references = opts.mode == Mode::XQuery;
    if let Some(p) = notes::query_text_refusal(&chars, references, opts.xml11, v40) {
        return Err(ReadError { code: "XPST0003".into(), message: format!("syntax error at {p}: a character query text may hold raw, not U+{:04X}", chars[p] as u32) });
    }
    let mut start = if opts.mode == Mode::XQuery { grammar31::p::Module } else { grammar31::p::Expr };
    let mut peg = Peg::new(&chars, opts.mode);
    peg.v40 = v40;
    // XQuery read under 4.0 reads XQuery 4.0's grammar (cl plan-0353); XPath
    // read under 4.0 the XPath 4.0 draft's over the XPath 3.1 REC's, from
    // [XPath] (PARSE-XPATH-40; cl plan-0360)
    if v40 && opts.mode == Mode::XQuery {
        peg.read_40();
    } else if v40 {
        peg.read_xpath_40();
        start = grammar_xpath40::p::XPath;
    }
    let tree = match peg.parse(start) {
        Ok(tree) => tree,
        // past the host's bound on the descent (cl plan-0559): refused by
        // the bound's name, as xpath-parse refuses past its MAX_DEPTH
        Err(e) if peg.too_deep => {
            let bound = peg.bound.unwrap_or_default();
            return Err(ReadError { code: "XPST0003".into(), message: format!("syntax error at {}: the text nests deeper than this host's stack takes: its descent passed {bound} productions (the host's descent bound, xdm::host::PAGE_DESCENT on a page)", e.position) });
        }
        // the XSLT 3.0 drafts' `map{ KEY := VALUE }' named: the code is the
        // grammar's, the message the implementation's to add (XPath 3.1
        // §2.3.2; cl plan-0729 item 3)
        Err(e) if pre_recommendation_map_entry(&chars) => return Err(ReadError { code: "XPST0003".into(), message: format!("syntax error at {}: declined:pre-recommendation-map-syntax — `map{{ KEY := VALUE }}' is the XSLT 3.0 drafts' map constructor, not the Recommendation's (XPath 3.1 §3.11.1.1 writes `KEY : VALUE'); expecting {:?}", e.position, e.expecting) }),
        Err(e) => return Err(ReadError { code: "XPST0003".into(), message: format!("syntax error at {}: expecting {:?}", e.position, e.expecting) }),
    };
    let mut r = actions::Reader::new(&chars, opts.mode);
    r.xml11 = opts.xml11;
    r.v40 = v40;
    r.update = opts.update;
    let ir = r.transform(&tree)?;
    // where the descent is bounded (a page), so is the IR the planner and
    // the evaluator recurse over (cl plan-0559)
    if peg.bound.is_some() && ir.depth() > xdm::host::PAGE_NESTING {
        return Err(ReadError { code: "XPST0003".into(), message: format!("syntax error: the text nests deeper than this host's stack takes: its IR nests {} deep, past {} (xdm::host::PAGE_NESTING)", ir.depth(), xdm::host::PAGE_NESTING) });
    }
    // MODULE-NAMESPACE-BINDINGS: a main or a library module's prolog's
    let module = tree.child(grammar31::p::MainModule).or_else(|| tree.child(grammar31::p::LibraryModule));
    let bindings = match module {
        Some(m) => r.prolog_namespace_bindings(m.child(grammar31::p::Prolog))?,
        None => Vec::new(),
    };
    Ok((ir, bindings))
}

/// Does the text write a map constructor's entry with `:=' between its key
/// and value — `map{ KEY := VALUE }', the XSLT 3.0 drafts' syntax, where
/// XPath 3.1 §3.11.1.1 (Map Constructors) writes `KEY : VALUE'? A scan of the
/// characters, string literals skipped: a `:=' at the top brace level of a
/// `map {' … `}'. Asked only of a text the grammar has refused, to name the
/// construct in its XPST0003 (cl plan-0729 item 3; the CL engine's
/// PRE-RECOMMENDATION-MAP-ENTRY-P).
pub fn pre_recommendation_map_entry(chars: &[char]) -> bool {
    let n = chars.len();
    let mut i = 0;
    while i + 3 <= n {
        if chars[i..i + 3] == ['m', 'a', 'p'] {
            let mut j = i + 3;
            while j < n && chars[j].is_whitespace() {
                j += 1;
            }
            if j < n && chars[j] == '{' {
                let (mut depth, mut delimiter) = (1usize, None);
                for k in j + 1..n {
                    let c = chars[k];
                    match delimiter {
                        Some(d) => {
                            if c == d {
                                delimiter = None;
                            }
                        }
                        None if c == '"' || c == '\'' => delimiter = Some(c),
                        None if c == '{' => depth += 1,
                        None if c == '}' => {
                            depth -= 1;
                            if depth == 0 {
                                break;
                            }
                        }
                        None if depth == 1 && c == ':' && chars.get(k + 1) == Some(&'=') => return true,
                        None => {}
                    }
                }
            }
        }
        i += 1;
    }
    false
}
