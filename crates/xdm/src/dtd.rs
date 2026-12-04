//! The DTD read whole, before the tree builder sees the text.
//!
//! The port of the engine's `src/dom/dtd.lisp`, extended by what the
//! engine's scanner does and quick-xml does not: GENERAL ENTITIES.
//! [`prepare`] takes a document's text and, when its prolog has a DOCTYPE:
//!
//! - reads the internal subset, then the external one (XML 1.0 §2.8: the
//!   internal subset is "considered to occur before" it), so the first
//!   declaration of a name binds (XML 1.0 §4.2, §3.3) across both;
//! - expands parameter entities between declarations and inside them,
//!   padded with a space each side (§4.4.8), and includes them in entity
//!   values (§4.4.5); resolves INCLUDE / IGNORE sections (XML 1.0 §3.4);
//! - collects the general entities: an internal one's replacement text
//!   (character references resolved, general references bypassed), an
//!   external parsed one's text, read from beside the DTD that declared it;
//! - removes the DOCTYPE from the text, leaving its line ends so every
//!   later line keeps its number, and expands the declared general-entity
//!   references in what follows (not in comments, PIs or CDATA) — the
//!   replacement text is parsed as though written there (XML 1.0 §4.4.2), which is
//!   what a textual substitution before parsing gives;
//! - answers the ATTLIST defaults and the element types declared with
//!   ELEMENT-ONLY content, whose whitespace text is no node (XSLT 3.0 §4.3;
//!   the Infoset's [element content whitespace]; two declarations of one
//!   type give that property no value, so they strip nothing).
//!
//! Anything it cannot read — a non-local or missing external subset, an
//! undeclared parameter entity, a malformed declaration — answers `None`,
//! and the builder keeps its old reading: the internal subset's ATTLIST
//! defaults only. The engine refuses the same documents the same way.
//!
//! THE EXTERNAL-ENTITY DOOR (cl plan-0442, decision 716): a SYSTEM
//! identifier is read only from what the host supplied
//! ([`with_supplied_files`]), or from the file system when the host opened
//! it for the call ([`with_file_system`]); otherwise it is refused BY NAME,
//! FODC0016 — the external subset when it is read, an external parameter
//! entity or parsed general entity when it is referenced (one declared and
//! never referenced is harmless) — as the CL engine's DOM:PARSE-XML refuses
//! an external identifier its caller did not grant (DOM:*TRUST-EXTERNAL*).
//! A non-local identifier is never fetched, so it is no question of trust:
//! it keeps the fallback above — unless the host gave its LOADER ([`with_loader`];
//! cl plan-0699), which is asked for every identifier by its absolute URI and
//! answers or does not. A RELATIVE one with no base to resolve it
//! against is no question of trust either: it is refused by name, FODC0002,
//! where the unsupplied one would be, whatever the host supplied or opened
//! (cl plan-0460, decision 737). Expansion is capped as the CL scanner caps
//! it ([`expansion_budget`]), refused by the same name.
//! Not modelled here, as the engine models it: an external entity's URI as
//! the base of the nodes it contributes.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use crate::error::{XdmError, XdmResult};

/// The marker PIs that bracket an external entity's text in the prepared
/// body. `xml`-prefixed targets are reserved (XML 1.0 §2.6), so no
/// document's own PI is mistaken for one.
pub(crate) const ENTITY_START: &str = "xml-xdm-entity-base";
pub(crate) const ENTITY_END: &str = "xml-xdm-entity-end";

/// A rewrite that is not made. `Fallback`: the document is read as before.
/// `Named`: the document is refused, by name — an external identifier the
/// host did not supply, or expansion past the budget (cl plan-0442).
enum Refused {
    Fallback,
    Named(XdmError),
}
use Refused::Fallback;
type R<T> = Result<T, Refused>;

/// Characters of entity replacement text a document of INPUT characters
/// may expand into — the "billion laughs" shape works through `%` as well
/// as `&`: sixteen times the input, at least a mebibyte, the CL scanner's
/// budget (src/dom/scaffold.lisp %SCAN-ENTITY-BUDGET; cl plan-0442).
pub fn expansion_budget(input: usize) -> usize {
    (16 * input).max(1024 * 1024)
}

/// The refusal past the budget, by the CL scanner's name.
fn over_budget() -> Refused {
    Refused::Named(XdmError::new("FODC0002", "XML parse error: entity expansion exceeds budget"))
}

/// What [`prepare`] answers for a document with a DOCTYPE it could read.
pub struct Prepared {
    /// The text with the DOCTYPE removed and general entities expanded.
    pub body: String,
    /// ATTLIST defaults, (element, attribute, value), in declaration order.
    pub defaults: Vec<(String, String, String)>,
    /// Element types declared (once) with element-only content.
    pub element_only: HashSet<String>,
    /// Attributes declared ID, IDREF or IDREFS: (element, attribute, type).
    pub attr_types: Vec<(String, String, crate::tree::AttrType)>,
    /// The unparsed entities declared (XML 1.0 §4.2.2).
    pub unparsed: Rc<[UnparsedEntity]>,
}

/// An unparsed entity: its name, its system identifier made absolute against
/// the file its declaration is in, and its public identifier, the whitespace
/// in it normalized (XML 1.0 §4.2.2).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnparsedEntity {
    pub name: String,
    pub uri: String,
    pub public: Option<String>,
}

enum Pe {
    Internal(String, Option<PathBuf>),
    External(PathBuf),
    /// An external one refused by name at its declaration (no base to
    /// resolve it against): raised when it is referenced.
    Refused(XdmError),
}

struct Frame {
    text: Vec<char>,
    pos: usize,
    base: Option<PathBuf>,
    name: Option<String>,
}

struct Flattener {
    frames: Vec<Frame>,
    pes: HashMap<String, Pe>,
    externals: HashMap<PathBuf, String>,
    /// NAME -> replacement text; None for an unparsed or unreadable one.
    general: HashMap<String, Option<String>>,
    /// The ATTLIST and ELEMENT declarations, parameter entities expanded.
    out: String,
    include_depth: usize,
    expanded: usize,
    /// What [`expansion_budget`] gives the document being prepared.
    budget: usize,
    /// NAME -> the refusal of a general entity whose SYSTEM identifier the
    /// host did not supply: raised when the entity is referenced.
    unsupplied: HashMap<String, XdmError>,
    /// The external subset is HTML's DTD, unread ([`html_entity_public_id`]):
    /// an undeclared name is supplied from HTML's table (cl plan-0472).
    html: bool,
    /// The document's URI is a `file:' one, and so are its entities'.
    file_uri: bool,
    unparsed: Vec<UnparsedEntity>,
}

fn is_space(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\r')
}

/// SYSTEM made absolute against BASE, the file the declaration was read
/// from. A `file:` URI is its path; any other scheme is not read. A
/// relative one with no absolute BASE to resolve it against is refused by
/// name, FODC0002 ([`unbased`]) — before the host's door is asked, so its
/// supply or opt-in changes nothing (cl plan-0460, decision 737).
fn resolve_system(system: &str, base: Option<&Path>) -> R<PathBuf> {
    // with a loader every identifier that resolves is a URI to ask it for
    if LOADER.with(|l| l.get()).is_some() && !system.is_empty() {
        let base = base.and_then(|b| b.to_str()).filter(|b| b.contains(':'));
        let absolute = system.split_once(':').is_some_and(|(s, _)| s.len() > 1 && s.chars().all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c)));
        match base {
            _ if absolute => return Ok(PathBuf::from(system)),
            Some(b) => return Ok(PathBuf::from(crate::rt::resolve_reference(system, b))),
            None => {}
        }
    }
    if let Some(rest) = system.strip_prefix("file://") {
        return Ok(PathBuf::from(rest));
    }
    if let Some(rest) = system.strip_prefix("file:") {
        return Ok(PathBuf::from(rest));
    }
    if let Some(colon) = system.find(':') {
        let scheme = &system[..colon];
        if colon > 1 && scheme.chars().all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c)) {
            return Err(Fallback);
        }
    }
    // ROOTED, not std's is_absolute: on wasm32-unknown-unknown (a page),
    // which is no unix, std takes every path for relative — `/a' among
    // them — where on unix and wasi the two agree (cl plan-0559)
    let path = Path::new(system);
    if path.has_root() {
        return Ok(normalize(path));
    }
    match base.and_then(|b| b.parent()) {
        Some(dir) if dir.has_root() => Ok(normalize(&dir.join(path))),
        // an empty literal keeps the fallback, as the CL engine's does
        _ if system.is_empty() => Err(Fallback),
        _ => Err(unbased(system)),
    }
}

/// HTML Standard §14.2's public identifiers, in the Standard's order — the
/// CL engine's +WHATWG-ENTITY-PUBLIC-IDS+ (src/dom/html5-character-references.lisp):
/// a DOCTYPE naming one has HTML's named character references
/// ([`crate::html5_references`]) as its external subset's entity
/// declarations.
const HTML_ENTITY_PUBLIC_IDS: &[&str] = &[
    "-//W3C//DTD XHTML 1.0 Transitional//EN",
    "-//W3C//DTD XHTML 1.1//EN",
    "-//W3C//DTD XHTML 1.0 Strict//EN",
    "-//W3C//DTD XHTML 1.0 Frameset//EN",
    "-//W3C//DTD XHTML Basic 1.0//EN",
    "-//W3C//DTD XHTML 1.1 plus MathML 2.0//EN",
    "-//W3C//DTD XHTML 1.1 plus MathML 2.0 plus SVG 1.1//EN",
    "-//W3C//DTD MathML 2.0//EN",
    "-//WAPFORUM//DTD XHTML Mobile 1.0//EN",
    "-//WAPFORUM//DTD XHTML Mobile 1.1//EN",
    "-//WAPFORUM//DTD XHTML Mobile 1.2//EN",
];

/// Is PUBLIC one of [`HTML_ENTITY_PUBLIC_IDS`], matched as XML 1.0 §4.2.2
/// matches a public identifier (white space collapsed, the ends trimmed)?
/// The CL engine's DOM::HTML-ENTITY-PUBLIC-ID-P.
fn html_entity_public_id(public: &str) -> bool {
    let normal = public.split([' ', '\t', '\n', '\r']).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ");
    HTML_ENTITY_PUBLIC_IDS.contains(&normal.as_str())
}

/// HTML's replacement text for NAME, as its DTD declares it: a `<' or `&'
/// a character reference, so it is data at the reference, never markup
/// (the CL engine's +PUBLIC-DTD-ENTITY-REPLACEMENTS+).
fn html_replacement(name: &str) -> Option<String> {
    let refs = crate::html5_references::HTML5_REFERENCES;
    let k = refs.binary_search_by(|(n, _)| n.as_bytes().cmp(name.as_bytes())).ok()?;
    let mut out = String::new();
    for &c in refs[k].1 {
        match c {
            60 => out.push_str("&#60;"),
            38 => out.push_str("&#38;"),
            c => out.push(char::from_u32(c)?),
        }
    }
    Some(out)
}

/// Does the prolog before the DOCTYPE (XML 1.0 §2.9) say standalone="yes"?
fn standalone_yes(prolog: &str) -> bool {
    let Some(decl) = prolog.strip_prefix("<?xml").and_then(|r| r.find("?>").map(|e| &r[..e])) else { return false };
    let Some(at) = decl.find("standalone") else { return false };
    let rest = decl[at + 10..].trim_start().strip_prefix('=').map(str::trim_start).unwrap_or("");
    rest.starts_with("\"yes\"") || rest.starts_with("'yes'")
}

/// The words of this module's two door refusals: the unbased identifier's
/// and the unsupplied one's.
const UNBASED_HEAD: &str = "the relative system identifier ";
const UNSUPPLIED_HEAD: &str = "the external entity ";

/// Is E one of this module's two door refusals — an external identifier
/// its host did not supply (FODC0016), or a relative one with no base to
/// resolve it against (FODC0002) — rather than a malformation (the
/// parser's FODC0002)? fn:parse-xml keeps their codes, as the CL engine's
/// does (cl plan-0472, decision 757); every other parse error is its
/// FODC0006.
pub fn named_refusal(e: &XdmError) -> bool {
    (e.code == "FODC0016" && e.message.starts_with(UNSUPPLIED_HEAD))
        || (e.code == "FODC0002" && e.message.starts_with(UNBASED_HEAD))
}

/// The refusal of a relative SYSTEM identifier with no base URI to resolve
/// it against: by the identifier as written (relative, it names no place
/// on the host), FODC0002 — the CL engine's DOM:SYSTEM-IDENTIFIER-UNBASED,
/// by the same words. Until cl plan-0460 it fell back unnamed (quick-xml's
/// `unrecognized entity`).
fn unbased(system: &str) -> Refused {
    Refused::Named(XdmError::new(
        "FODC0002",
        format!("{UNBASED_HEAD}{system:?} has no base URI to resolve it against"),
    ))
}

/// PATH with `.` and `..` segments removed.
fn normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

thread_local! {
    /// Files a caller supplies by path for the extent of
    /// [`with_supplied_files`], read before the file system.
    static SUPPLIED: std::cell::RefCell<HashMap<PathBuf, String>> = std::cell::RefCell::new(HashMap::new());
}

/// BODY with FILES readable as external entities and subsets at their
/// paths, before the file system is asked: what lets a caller whose
/// documents are not on disk (an export's, under a virtual root) resolve
/// the system identifiers they declare. The previous set is restored after.
pub fn with_supplied_files<T>(files: HashMap<PathBuf, String>, body: impl FnOnce() -> T) -> T {
    let before = SUPPLIED.with(|s| std::mem::replace(&mut *s.borrow_mut(), files));
    let out = body();
    SUPPLIED.with(|s| *s.borrow_mut() = before);
    out
}

/// A host's loader: the bytes at an absolute URI, or none.
pub type Loader<'l> = &'l dyn Fn(&str) -> Option<Vec<u8>>;

thread_local! {
    /// The loader in force, its lifetime erased: [`with_loader`]'s extent is
    /// inside its borrow.
    static LOADER: std::cell::Cell<Option<Loader<'static>>> = const { std::cell::Cell::new(None) };
}

/// BODY with LOADER asked for the external entities and subsets the documents
/// it parses name, each by its SYSTEM identifier resolved against the URI of
/// the document or entity that names it (cl plan-0699): the host's grant of
/// what it would load as a module or a document, where it has no file system —
/// a page. What it gives none of keeps the rules above. The previous loader is
/// in force again after, a panic included.
pub fn with_loader<T>(loader: Loader<'_>, body: impl FnOnce() -> T) -> T {
    struct Restore(Option<Loader<'static>>);
    impl Drop for Restore {
        fn drop(&mut self) {
            LOADER.with(|l| l.set(self.0));
        }
    }
    // SAFETY: the reference is read only through LOADER, which holds it from
    // here until `_restore' is dropped, on this thread, inside LOADER's borrow
    let erased = unsafe { std::mem::transmute::<Loader<'_>, Loader<'static>>(loader) };
    let _restore = Restore(LOADER.with(|l| l.replace(Some(erased))));
    body()
}

/// The text the loader in force has at the URI PATH is, if any.
fn loaded(path: &Path) -> Option<String> {
    let bytes = LOADER.with(|l| l.get())?(path.to_str()?)?;
    crate::reader::decode(&bytes).ok()
}

/// What a document's URI is to its DTD's reader: a file's path, or with a
/// loader in force the URI itself.
fn location(base: &str) -> PathBuf {
    if LOADER.with(|l| l.get()).is_some() && base.contains(':') {
        return PathBuf::from(base);
    }
    PathBuf::from(base.strip_prefix("file://").unwrap_or(base))
}

/// PATH as a file's, where it is a `file:' URI a loader did not answer for.
fn as_file(path: &Path) -> R<PathBuf> {
    match path.to_str() {
        Some(p) if p.starts_with("file://") => Ok(PathBuf::from(&p[7..])),
        // nothing but a loader reads what is not local
        Some(p) if p.split_once(':').is_some_and(|(s, _)| s.len() > 1 && s.chars().all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c))) => Err(Fallback),
        _ => Ok(path.to_path_buf()),
    }
}

thread_local! {
    /// Whether the host opened the file system to external identifiers for
    /// the extent of [`with_file_system`]. Closed by default (cl plan-0442).
    static FILE_SYSTEM: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// BODY with the file system open to the external entities and subsets
/// the documents it parses name — the host's explicit opt-in, for a host
/// whose documents are its own (a stylesheet runner reading its corpus
/// from disk). Without it a SYSTEM identifier the host did not supply
/// ([`with_supplied_files`]) is refused by name, FODC0016: a document from
/// another party reads none of the host's files (cl plan-0442, decision
/// 716). The previous state is restored after, a panic included.
pub fn with_file_system<T>(body: impl FnOnce() -> T) -> T {
    struct Restore(bool);
    impl Drop for Restore {
        fn drop(&mut self) {
            FILE_SYSTEM.with(|f| f.set(self.0));
        }
    }
    let _restore = Restore(FILE_SYSTEM.with(|f| f.replace(true)));
    body()
}

/// Is the file system open to external identifiers here ([`with_file_system`])?
pub(crate) fn file_system_open() -> bool {
    FILE_SYSTEM.with(|f| f.get())
}

/// BODY under [`with_file_system`] when OPEN, else as it is: what
/// [`crate::host::deep`] carries to the thread it runs a body on (cl plan-0729).
pub(crate) fn with_file_system_if<T>(open: bool, body: impl FnOnce() -> T) -> T {
    if open {
        with_file_system(body)
    } else {
        body()
    }
}

/// The refusal of an external identifier at PATH that the host neither
/// supplied nor opened the file system to: by the file's name only, as
/// the CL engine's EXTERNAL-RESOURCE-UNTRUSTED reports it (the report can
/// reach another party).
fn unsupplied(path: &Path) -> Refused {
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    Refused::Named(XdmError::new(
        "FODC0016",
        format!(
            "{UNSUPPLIED_HEAD}{name:?} is an external resource its host did not supply \
             (dtd::with_supplied_files), and the file system is not open to it (dtd::with_file_system)"
        ),
    ))
}

/// The text of an external entity or subset: line ends normalised
/// (§2.11), its text declaration removed (§4.3.1). Only what the host
/// supplied, or what the host's resolver reads (natively the file system;
/// cl plan-0559) under [`with_file_system`]; otherwise the
/// named refusal [`unsupplied`].
/// The text of the external entity or subset at PATH, and where it was: the
/// loader's URI, or the file's path.
fn read_external(path: &Path) -> R<(String, PathBuf)> {
    let given = loaded(path);
    let file;
    let path = match &given {
        Some(_) => path,
        None => {
            file = as_file(path)?;
            &file
        }
    };
    let supplied = SUPPLIED.with(|s| s.borrow().get(path).cloned());
    let text = match given.or(supplied) {
        Some(t) => t,
        None if FILE_SYSTEM.with(|f| f.get()) => crate::host::read_text(path).map_err(|_| Fallback)?,
        None => return Err(unsupplied(path)),
    };
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let text = text.strip_prefix('\u{feff}').unwrap_or(&text).to_string();
    if text.starts_with("<?xml") {
        if let Some(end) = text.find("?>") {
            return Ok((text[end + 2..].to_string(), path.to_path_buf()));
        }
    }
    Ok((text, path.to_path_buf()))
}

impl Flattener {
    fn new(budget: usize) -> Self {
        Flattener {
            frames: Vec::new(),
            pes: HashMap::new(),
            externals: HashMap::new(),
            general: HashMap::new(),
            out: String::new(),
            include_depth: 0,
            expanded: 0,
            budget,
            unsupplied: HashMap::new(),
            html: false,
            file_uri: false,
            unparsed: Vec::new(),
        }
    }

    /// The current frame, popping every exhausted one above the bottom.
    fn frame(&mut self) -> &mut Frame {
        while self.frames.len() > 1 {
            let top = self.frames.last().expect("a frame");
            if top.pos < top.text.len() {
                break;
            }
            self.frames.pop();
        }
        self.frames.last_mut().expect("a frame")
    }

    fn peek(&mut self) -> Option<char> {
        let f = self.frame();
        f.text.get(f.pos).copied()
    }

    fn advance(&mut self, k: usize) {
        self.frame().pos += k;
    }

    /// Does the current frame continue with S? Markup does not straddle a
    /// parameter entity's boundary (§4.4.8), so one frame is where to look.
    fn at(&mut self, s: &str) -> bool {
        let f = self.frame();
        let mut k = f.pos;
        for c in s.chars() {
            if f.text.get(k) != Some(&c) {
                return false;
            }
            k += 1;
        }
        true
    }

    /// Is the `%` at point a reference — a name follows, not white space?
    fn pe_ref_p(&mut self) -> bool {
        let f = self.frame();
        match f.text.get(f.pos + 1) {
            Some(c) if !is_space(*c) => f.text[f.pos + 1..].contains(&';'),
            _ => false,
        }
    }

    fn pe_ref(&mut self) -> R<String> {
        let f = self.frame();
        let semi = f.text[f.pos..].iter().position(|c| *c == ';').ok_or(Fallback)? + f.pos;
        let name: String = f.text[f.pos + 1..semi].iter().collect();
        f.pos = semi + 1;
        Ok(name)
    }

    fn skip_ws(&mut self, expand: bool) -> R<()> {
        loop {
            match self.peek() {
                Some(c) if is_space(c) => self.advance(1),
                Some('%') if expand && self.pe_ref_p() => {
                    let name = self.pe_ref()?;
                    self.push_pe(&name)?;
                }
                _ => return Ok(()),
            }
        }
    }

    fn read_name(&mut self) -> R<String> {
        let f = self.frame();
        let start = f.pos;
        while let Some(c) = f.text.get(f.pos) {
            if is_space(*c) || ">\"'%[".contains(*c) {
                break;
            }
            f.pos += 1;
        }
        if f.pos == start {
            return Err(Fallback);
        }
        Ok(f.text[start..f.pos].iter().collect())
    }

    /// The quoted literal at point, delimiters stripped; (start, end) of
    /// its content in the current frame too.
    fn read_literal(&mut self) -> R<(String, usize, usize)> {
        let f = self.frame();
        let q = *f.text.get(f.pos).ok_or(Fallback)?;
        if q != '"' && q != '\'' {
            return Err(Fallback);
        }
        let start = f.pos + 1;
        let end = f.text[start..].iter().position(|c| *c == q).ok_or(Fallback)? + start;
        f.pos = end + 1;
        Ok((f.text[start..end].iter().collect(), start, end))
    }

    fn external_text(&mut self, path: &Path) -> R<String> {
        if let Some(t) = self.externals.get(path) {
            return Ok(t.clone());
        }
        let (text, _) = read_external(path)?;
        self.externals.insert(path.to_path_buf(), text.clone());
        Ok(text)
    }

    /// (replacement, base, internal?) of the parameter entity NAME.
    fn pe_text(&mut self, name: &str) -> R<(String, Option<PathBuf>, bool)> {
        match self.pes.get(name) {
            Some(Pe::Internal(t, b)) => Ok((t.clone(), b.clone(), true)),
            Some(Pe::External(p)) => {
                let p = p.clone();
                let t = self.external_text(&p)?;
                Ok((t, Some(p), false))
            }
            Some(Pe::Refused(e)) => Err(Refused::Named(e.clone())),
            None => Err(Fallback),
        }
    }

    fn charge(&mut self, n: usize) -> R<()> {
        self.expanded += n;
        if self.expanded > self.budget {
            Err(over_budget())
        } else {
            Ok(())
        }
    }

    /// Continue reading in NAME's replacement text, a space each side.
    fn push_pe(&mut self, name: &str) -> R<()> {
        if self.frames.iter().any(|f| f.name.as_deref() == Some(name)) {
            return Err(Fallback); // WFC No Recursion
        }
        let (text, base, _) = self.pe_text(name)?;
        self.charge(text.len())?;
        let mut chars = vec![' '];
        chars.extend(text.chars());
        chars.push(' ');
        self.frames.push(Frame { text: chars, pos: 0, base, name: Some(name.to_string()) });
        Ok(())
    }

    /// The replacement text of an entity value (§4.5): character references
    /// resolved, general references bypassed, parameter references included
    /// — an internal one's text is final, an external one's read the same
    /// way, recursively.
    fn replacement(&mut self, text: &[char], out: &mut String, active: &mut Vec<String>) -> R<()> {
        let mut k = 0;
        while k < text.len() {
            let c = text[k];
            if c == '&' && text.get(k + 1) == Some(&'#') {
                let semi = text[k..].iter().position(|c| *c == ';').ok_or(Fallback)? + k;
                let body: String = text[k + 2..semi].iter().collect();
                let code = match body.strip_prefix('x') {
                    Some(hex) => u32::from_str_radix(hex, 16),
                    None => body.parse::<u32>(),
                }
                .map_err(|_| Fallback)?;
                out.push(char::from_u32(code).ok_or(Fallback)?);
                k = semi + 1;
            } else if c == '%' && text.get(k + 1).map_or(false, |c| !is_space(*c)) {
                let semi = text[k..].iter().position(|c| *c == ';').ok_or(Fallback)? + k;
                let name: String = text[k + 1..semi].iter().collect();
                if active.contains(&name) {
                    return Err(Fallback);
                }
                let (pe, _, internal) = self.pe_text(&name)?;
                self.charge(pe.len())?;
                if internal {
                    out.push_str(&pe);
                } else {
                    active.push(name);
                    let chars: Vec<char> = pe.chars().collect();
                    self.replacement(&chars, out, active)?;
                    active.pop();
                }
                k = semi + 1;
            } else {
                out.push(c);
                k += 1;
            }
        }
        Ok(())
    }

    /// (system, public) of the ExternalID at point (§4.2.2); a NOTATION's
    /// PUBLIC may stand alone (§4.7).
    fn external_id(&mut self) -> R<(Option<String>, Option<String>)> {
        if self.at("SYSTEM") {
            self.advance(6);
            self.skip_ws(true)?;
            Ok((Some(self.read_literal()?.0), None))
        } else if self.at("PUBLIC") {
            self.advance(6);
            self.skip_ws(true)?;
            let public = self.read_literal()?.0;
            self.skip_ws(true)?;
            let system = match self.peek() {
                Some('"') | Some('\'') => Some(self.read_literal()?.0),
                _ => None,
            };
            Ok((system, Some(public)))
        } else {
            Err(Fallback)
        }
    }

    /// `<!ENTITY …>`: a parameter entity is recorded, a general one
    /// collected; the first declaration of a name binds.
    fn entity_decl(&mut self) -> R<()> {
        self.advance(8);
        self.skip_ws(true)?;
        let pe = self.peek() == Some('%') && !self.pe_ref_p();
        if pe {
            self.advance(1);
            self.skip_ws(true)?;
        }
        let name = self.read_name()?;
        self.skip_ws(true)?;
        let base = self.frame().base.clone();
        let mut value = None;
        let mut system = None;
        let mut public = None;
        let mut ndata = false;
        if matches!(self.peek(), Some('"') | Some('\'')) {
            let (_, start, end) = self.read_literal()?;
            let chars: Vec<char> = self.frame().text[start..end].to_vec();
            let mut out = String::new();
            self.replacement(&chars, &mut out, &mut Vec::new())?;
            value = Some(out);
        } else {
            let (sys, id) = self.external_id()?;
            public = id;
            system = Some(sys.ok_or(Fallback)?);
            self.skip_ws(true)?;
            if self.at("NDATA") {
                self.advance(5);
                self.skip_ws(true)?;
                self.read_name()?;
                ndata = true;
            }
        }
        self.skip_ws(true)?;
        if self.peek() != Some('>') {
            return Err(Fallback);
        }
        self.advance(1);
        if pe {
            if !self.pes.contains_key(&name) {
                let entry = match value {
                    Some(v) => Pe::Internal(v, base),
                    // refused by name when REFERENCED, as a general entity is
                    None => match resolve_system(&system.expect("a system id"), base.as_deref()) {
                        Ok(p) => Pe::External(p),
                        Err(Refused::Named(e)) => Pe::Refused(e),
                        Err(Fallback) => return Err(Fallback),
                    },
                };
                self.pes.insert(name, entry);
            }
        } else if !self.general.contains_key(&name) {
            let text = match (value, ndata) {
                (Some(v), _) => Some(v),
                (None, true) => {
                    let system = system.expect("a system id");
                    // what no file or loader reads is a URI still
                    let uri = match resolve_system(&system, base.as_deref()) {
                        Ok(p) => p.to_string_lossy().into_owned(),
                        Err(_) => system,
                    };
                    let uri = if self.file_uri && uri.starts_with('/') { format!("file://{uri}") } else { uri };
                    self.unparsed.push(UnparsedEntity { name: name.clone(), uri, public: public.map(|p| p.split_ascii_whitespace().collect::<Vec<_>>().join(" ")) });
                    None
                }
                // Bracketed by marker PIs naming the entity's URI, which the
                // tree builder reads as the base of the nodes the entity
                // begins (XDM 3.1 §5.2) and makes no node of. An external
                // entity may not be referenced in an attribute value (XML
                // 1.0 WFC: No External Entity References), so the markers
                // only ever land in content.
                // One the host did not supply is refused when it is
                // REFERENCED (expand): declared alone it is harmless.
                (None, false) => match resolve_system(&system.expect("a system id"), base.as_deref())
                    .and_then(|p| {
                        read_external(&p).map(|(t, at)| {
                            format!("<?{ENTITY_START} {}?>{t}<?{ENTITY_END}?>", at.to_string_lossy())
                        })
                    }) {
                    Ok(t) => Some(t),
                    Err(Refused::Named(e)) => {
                        self.unsupplied.insert(name.clone(), e);
                        None
                    }
                    Err(Fallback) => None,
                },
            };
            self.general.insert(name, text);
        }
        Ok(())
    }

    /// An ATTLIST, ELEMENT or NOTATION declaration copied to its `>`:
    /// parameter entities expanded, white space collapsed, a literal's line
    /// ends made spaces (a default normalises them so anyway, §3.3.3).
    fn copy_decl(&mut self) -> R<()> {
        self.out.push(' ');
        let mut spaced = false;
        loop {
            let c = self.peek().ok_or(Fallback)?;
            if is_space(c) {
                self.advance(1);
                spaced = true;
            } else if c == '%' && self.pe_ref_p() {
                let name = self.pe_ref()?;
                self.push_pe(&name)?;
            } else {
                if spaced {
                    self.out.push(' ');
                    spaced = false;
                }
                if c == '"' || c == '\'' {
                    let (lit, _, _) = self.read_literal()?;
                    self.out.push(c);
                    self.out.push_str(&lit.replace('\n', " "));
                    self.out.push(c);
                } else {
                    self.out.push(c);
                    self.advance(1);
                    if c == '>' {
                        return Ok(());
                    }
                }
            }
        }
    }

    fn conditional(&mut self) -> R<()> {
        self.advance(3);
        self.skip_ws(true)?;
        if self.at("INCLUDE") {
            self.advance(7);
            self.skip_ws(true)?;
            if self.peek() != Some('[') {
                return Err(Fallback);
            }
            self.advance(1);
            self.include_depth += 1;
            Ok(())
        } else if self.at("IGNORE") {
            self.advance(6);
            self.skip_ws(true)?;
            if self.peek() != Some('[') {
                return Err(Fallback);
            }
            self.advance(1);
            let mut depth = 1;
            while depth > 0 {
                if self.peek().is_none() {
                    return Err(Fallback);
                } else if self.at("<![") {
                    depth += 1;
                    self.advance(3);
                } else if self.at("]]>") {
                    depth -= 1;
                    self.advance(3);
                } else {
                    self.advance(1);
                }
            }
            Ok(())
        } else {
            Err(Fallback)
        }
    }

    fn skip_past(&mut self, s: &str) -> R<()> {
        while self.peek().is_some() && !self.at(s) {
            self.advance(1);
        }
        if self.peek().is_none() {
            return Err(Fallback);
        }
        self.advance(s.chars().count());
        Ok(())
    }

    /// Read the subset TEXT, resolving against BASE, to its end.
    fn run(&mut self, text: &str, base: Option<PathBuf>) -> R<()> {
        self.frames = vec![Frame { text: text.chars().collect(), pos: 0, base, name: None }];
        loop {
            self.skip_ws(false)?;
            let c = match self.peek() {
                None => return Ok(()),
                Some(c) => c,
            };
            if c == '%' && self.pe_ref_p() {
                let name = self.pe_ref()?;
                self.push_pe(&name)?;
            } else if self.at("<!--") {
                self.skip_past("-->")?;
            } else if self.at("<?") {
                self.skip_past("?>")?;
            } else if self.at("<![") {
                self.conditional()?;
            } else if self.include_depth > 0 && self.at("]]>") {
                self.advance(3);
                self.include_depth -= 1;
            } else if self.at("<!ENTITY") {
                self.entity_decl()?;
            } else if self.at("<!ATTLIST") || self.at("<!ELEMENT") || self.at("<!NOTATION") {
                self.copy_decl()?;
            } else {
                return Err(Fallback);
            }
        }
    }
}

/// The index just past the `>` closing the DOCTYPE at START, stepping over
/// literals, comments and the internal subset's brackets.
fn doctype_end(xml: &[u8], start: usize) -> Option<usize> {
    let mut i = start + 9;
    let mut depth: i32 = 0;
    while i < xml.len() {
        match xml[i] {
            b'"' | b'\'' => {
                let q = xml[i];
                i += 1 + xml[i + 1..].iter().position(|b| *b == q)?;
            }
            b'<' if xml[i..].starts_with(b"<!--") => {
                i += 4 + xml[i + 4..].windows(3).position(|w| w == b"-->")? + 2;
            }
            b'[' => depth += 1,
            b']' => depth -= 1,
            b'>' if depth <= 0 => return Some(i + 1),
            _ => {}
        }
        i += 1;
    }
    None
}

/// (start, end) of the prolog's DOCTYPE, or None when it has none.
fn doctype_span(xml: &str) -> Option<(usize, usize)> {
    let b = xml.as_bytes();
    let mut i = if xml.starts_with('\u{feff}') { 3 } else { 0 };
    loop {
        while i < b.len() && matches!(b[i], b' ' | b'\t' | b'\n' | b'\r') {
            i += 1;
        }
        let rest = &b[i..];
        if rest.starts_with(b"<!--") {
            i += 4 + rest[4..].windows(3).position(|w| w == b"-->")? + 3;
        } else if rest.starts_with(b"<!DOCTYPE") {
            return Some((i, doctype_end(b, i)?));
        } else if rest.starts_with(b"<?") {
            i += 2 + rest[2..].windows(2).position(|w| w == b"?>")? + 2;
        } else {
            return None;
        }
    }
}

/// The element types OUT (the copied declarations) declares element-only,
/// once each (§3.2.1 `children`: a parenthesised model not opening with
/// #PCDATA).
fn element_only(out: &str) -> HashSet<String> {
    let mut seen: HashMap<String, bool> = HashMap::new();
    let mut rest = out;
    while let Some(at) = rest.find("<!ELEMENT") {
        rest = &rest[at + 9..];
        let decl = rest.trim_start();
        let name_end = decl.find(|c: char| is_space(c) || c == '(' || c == '>').unwrap_or(decl.len());
        let name = decl[..name_end].to_string();
        let spec = decl[name_end..].trim_start();
        let only = spec.starts_with('(') && !spec[1..].trim_start().starts_with("#PCDATA");
        match seen.get(&name) {
            Some(_) => {
                seen.insert(name, false);
            }
            None => {
                seen.insert(name, only);
            }
        }
    }
    seen.into_iter().filter(|(_, only)| *only).map(|(n, _)| n).collect()
}

/// The expansion's name in a quota's refusal, when no builtin is running
/// (cl plan-0474).
const EXPANSION: &str = "a DTD's entity expansion";

/// MORE appended to OUT, the body being expanded: its growth asked for
/// first, as the String will make it — to twice its capacity, past what
/// MORE needs — and its bytes read against the deadline, a build's bytes
/// by STRIDE (cl plan-0474, decision 763: up to sixteen times the input was
/// expanded unasked and unread before the tree builder's first ask, 135 MB
/// held under a ceiling of 64 MiB).
fn grow(out: &mut String, more: &str) -> R<()> {
    if out.len() + more.len() > out.capacity() {
        let want = (out.len() + more.len()).max(2 * out.capacity());
        crate::metered::ask_running(want, EXPANSION).map_err(Refused::Named)?;
        out.reserve_exact(want - out.len());
    }
    crate::metered::due_running(more.len() / crate::metered::STRIDE + 1, EXPANSION).map_err(Refused::Named)?;
    out.push_str(more);
    Ok(())
}

/// TEXT with the declared general-entity references expanded, recursively,
/// outside comments, PIs and CDATA sections. Character references, the five
/// predefined entities and undeclared names are left for the parser. LITERAL:
/// TEXT is a replacement in an attribute's value, where a quotation mark is
/// data (XML 1.0 §4.4.5, `Included in Literal') and is written as a reference,
/// or it would end the value (cl plan-0699: DocBook's entities.ent).
fn expand(text: &str, df: &Flattener, out: &mut String, active: &mut Vec<String>, spent: &mut usize, literal: bool) -> R<()> {
    let mut i = 0;
    let mut copied = 0;
    let b = text.as_bytes();
    let put = |out: &mut String, s: &str| if literal && s.contains(['"', '\'']) { grow(out, &s.replace('"', "&#34;").replace('\'', "&#39;")) } else { grow(out, s) };
    // in a tag, and in a value of it quoted so
    let (mut tag, mut quote) = (false, 0);
    while i < b.len() {
        let skip = |open: &str, close: &str| -> Option<usize> {
            if text[i..].starts_with(open) {
                text[i + open.len()..].find(close).map(|p| i + open.len() + p + close.len())
            } else {
                None
            }
        };
        if literal || quote != 0 {
            if !literal && b[i] == quote {
                quote = 0;
            }
        } else if tag && matches!(b[i], b'"' | b'\'') {
            quote = b[i];
        } else if b[i] == b'>' {
            tag = false;
        }
        if b[i] == b'<' && !literal && quote == 0 {
            if let Some(end) = skip("<!--", "-->").or_else(|| skip("<![CDATA[", "]]>")).or_else(|| skip("<?", "?>")) {
                i = end;
                continue;
            }
            tag = true;
            i += 1;
        } else if b[i] == b'&' {
            let semi = text[i..].find(';').map(|p| i + p);
            let name = semi.map(|s| &text[i + 1..s]);
            match (semi, name) {
                (Some(s), Some(name))
                    if !name.is_empty()
                        && !name.starts_with('#')
                        && !name.contains(|c: char| is_space(c) || "<&\"'".contains(c))
                        && !matches!(name, "lt" | "gt" | "amp" | "quot" | "apos") =>
                {
                    if let Some(e) = df.unsupplied.get(name) {
                        return Err(Refused::Named(e.clone()));
                    }
                    // declared, or (HTML's DTD unread) supplied from its table
                    let found = match df.general.get(name) {
                        Some(Some(r)) => Some(std::borrow::Cow::Borrowed(r.as_str())),
                        None if df.html => html_replacement(name).map(std::borrow::Cow::Owned),
                        _ => None,
                    };
                    match found {
                        Some(replacement) => {
                            if active.iter().any(|a| a == name) {
                                return Err(Fallback);
                            }
                            *spent += replacement.len();
                            if *spent > df.budget {
                                return Err(over_budget());
                            }
                            put(out, &text[copied..i])?;
                            active.push(name.to_string());
                            expand(&replacement, df, out, active, spent, literal || quote != 0)?;
                            active.pop();
                            i = s + 1;
                            copied = i;
                        }
                        _ => i = s + 1,
                    }
                }
                _ => i += 1,
            }
        } else {
            i += 1;
        }
    }
    put(out, &text[copied..])
}

/// XML (line ends already normalised) prepared for the tree builder — see
/// the module documentation. BASE is the file the text was read from, if
/// any: what the DTD's relative system identifiers resolve against. None
/// when there is no DOCTYPE, or it cannot be read whole; an error when the
/// document is refused by name — an external identifier its host did not
/// supply, FODC0016, or expansion past [`expansion_budget`] (cl plan-0442).
pub fn prepare(xml: &str, base: Option<&str>) -> XdmResult<Option<Prepared>> {
    let Some((start, end)) = doctype_span(xml) else { return Ok(None) };
    // a `file:` URI names the file at its path; read as a path it was not
    // absolute, and every relative system identifier was refused
    let file_uri = base.is_some_and(|b| b.starts_with("file://"));
    let base = base.map(location);
    match prepare_1(xml, start, end, base, file_uri) {
        Ok(p) => Ok(Some(p)),
        Err(Fallback) => Ok(None),
        Err(Refused::Named(e)) => Err(e),
    }
}

fn prepare_1(xml: &str, start: usize, end: usize, base: Option<PathBuf>, file_uri: bool) -> R<Prepared> {
    let mut e = declarations(xml, start, end, base, file_uri)?;
    let mut body = String::with_capacity(xml.len());
    body.push_str(&xml[..start]);
    for _ in 0..xml[start..end].matches('\n').count() {
        body.push('\n');
    }
    expand(&xml[end..], &e.df, &mut body, &mut Vec::new(), &mut e.spent, false)?;
    Ok(Prepared { body, defaults: e.defaults, element_only: e.element_only, attr_types: e.attr_types, unparsed: e.unparsed })
}

/// A DTD read before its document's content is (cl plan-0699): what
/// [`Prepared`] declares, and the general entities, to expand in the content
/// as it comes.
pub(crate) struct Entities {
    df: Flattener,
    spent: usize,
    pub defaults: Vec<(String, String, String)>,
    pub element_only: HashSet<String>,
    pub attr_types: Vec<(String, String, crate::tree::AttrType)>,
    pub unparsed: Rc<[UnparsedEntity]>,
}

impl Entities {
    /// The entity references of TEXT — whole markup, and the text before it —
    /// expanded, held to the budget of READ characters of input.
    pub fn expand(&mut self, text: &str, read: usize) -> XdmResult<String> {
        self.df.budget = expansion_budget(read);
        let mut out = String::with_capacity(text.len());
        match expand(text, &self.df, &mut out, &mut Vec::new(), &mut self.spent, false) {
            Ok(()) => Ok(out),
            // a whole document is read again with no entity declared, and
            // then refused for the reference
            Err(Fallback) => Err(XdmError::new("FODC0002", "XML parse error: an entity refers to itself")),
            Err(Refused::Named(e)) => Err(e),
        }
    }
}

/// The DTD of the DOCTYPE at START to END of XML, the document's text as far
/// as that; None where it cannot be read whole, as [`prepare`].
pub(crate) fn read(xml: &str, start: usize, end: usize, base: Option<&str>) -> XdmResult<Option<Entities>> {
    let file_uri = base.is_some_and(|b| b.starts_with("file://"));
    let base = base.map(location);
    match declarations(xml, start, end, base, file_uri) {
        Ok(e) => Ok(Some(e)),
        Err(Fallback) => Ok(None),
        Err(Refused::Named(e)) => Err(e),
    }
}

fn declarations(xml: &str, start: usize, end: usize, base: Option<PathBuf>, file_uri: bool) -> R<Entities> {
    let doctype = &xml[start..end];
    let head_end = doctype.find(['[', '>']).unwrap_or(doctype.len());
    let subset = if doctype.as_bytes().get(head_end) == Some(&b'[') {
        let close = doctype.rfind(']').ok_or(Fallback)?;
        &doctype[head_end + 1..close]
    } else {
        ""
    };
    let mut df = Flattener::new(expansion_budget(xml.len()));
    df.file_uri = file_uri;
    // The head is `name ExternalID?`: read it as a frame of its own.
    df.frames = vec![Frame { text: doctype[9..head_end].chars().collect(), pos: 0, base: None, name: None }];
    df.skip_ws(false)?;
    df.read_name().ok();
    df.skip_ws(false)?;
    let (system, public) = if df.at("SYSTEM") || df.at("PUBLIC") { df.external_id()? } else { (None, None) };
    df.run(subset, base.clone())?;
    if let Some(system) = system {
        // a loader that has not HTML's DTD leaves it to the table below
        let html = public.as_deref().is_some_and(html_entity_public_id);
        let resolved = resolve_system(&system, base.as_deref()).and_then(|p| if html && LOADER.with(|l| l.get()).is_some() && df.external_text(&p).is_err() { Err(Fallback) } else { Ok(p) });
        match resolved {
            Ok(path) => {
                let text = df.external_text(&path)?;
                df.run(&text, Some(path))?;
            }
            // HTML's DTD, its literal non-local or relative with no base:
            // never what supplies the declarations — the table does — so
            // the subset is left unread and nothing is opened, whatever the
            // host supplied or opened (cl plan-0472, decision 756; an
            // unbased one was refused by cl plan-0460). Not under
            // standalone="yes" (XML 1.0 §4.1 WFC: Entity Declared), and not
            // beside a general entity the internal subset declares, which
            // the CL engine's scanner refuses as not modelled: the old
            // reading for both
            Err(_) if public.as_deref().is_some_and(html_entity_public_id) => {
                if standalone_yes(&xml[..start]) || !df.general.is_empty() {
                    return Err(Fallback);
                }
                df.html = true;
            }
            Err(refused) => return Err(refused),
        }
    }
    if df.include_depth != 0 {
        return Err(Fallback);
    }
    let mut defaults = Vec::new();
    crate::tree::attlist_defaults(&df.out, &mut defaults);
    Ok(Entities { defaults, element_only: element_only(&df.out), attr_types: crate::tree::attlist_types(&df.out), unparsed: std::mem::take(&mut df.unparsed).into(), df, spent: 0 })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parameter_entities_conditional_sections_and_precedence() {
        let xml = "<!DOCTYPE d [\n<!ENTITY % inc \"INCLUDE\">\n<!ENTITY % pv \"piece\">\n\
                   <![%inc;[ <!ATTLIST e a CDATA \"yes\"> ]]>\n<![IGNORE[ <!ATTLIST e b CDATA \"no\"> ]]>\n\
                   <!ATTLIST e a CDATA \"second\">\n<!ENTITY g \"a %pv; of &#60;x/>\">\n\
                   <!ELEMENT d (e*)>\n<!ELEMENT e ANY>\n]>\n<d>&g;</d>";
        let p = prepare(xml, None).unwrap().expect("prepared");
        // Every declaration, in order: the builder supplies the FIRST (§3.3)
        // and skips the rest; nothing from the IGNORE section.
        assert_eq!(p.defaults[0], ("e".into(), "a".into(), "yes".into()));
        assert!(p.defaults.iter().all(|(_, a, _)| a != "b"));
        assert!(p.body.ends_with("<d>a piece of <x/></d>"));
        assert_eq!(p.body.matches('\n').count(), xml.matches('\n').count());
        assert!(p.element_only.contains("d") && !p.element_only.contains("e"));
    }

    #[test]
    fn unreadable_external_subset_is_not_rewritten() {
        // the file system opened by the host, and no such file: the old reading
        let opened = with_file_system(|| prepare("<!DOCTYPE d SYSTEM \"no-such.dtd\"><d/>", Some("/nowhere/x.xml")));
        assert!(matches!(opened, Ok(None)));
        // not opened: refused by name, before anything is looked for (cl plan-0442)
        let closed = prepare("<!DOCTYPE d SYSTEM \"no-such.dtd\"><d/>", Some("/nowhere/x.xml"));
        assert!(matches!(&closed, Err(e) if e.code == "FODC0016"), "{:?}", closed.err());
        assert!(matches!(prepare("<d/>", None), Ok(None)));
    }

    #[test]
    fn two_declarations_strip_nothing() {
        let p = prepare("<!DOCTYPE d [<!ELEMENT d (e)><!ELEMENT d (e)>]><d/>", None).unwrap().expect("prepared");
        assert!(p.element_only.is_empty());
    }
}
