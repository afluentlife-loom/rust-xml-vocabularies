//! cl plan-0635 (decisions 1056, 1104): route A as the engine of an XSLT
//! polyfill — the module a page loads (wasm32-unknown-unknown, a cdylib)
//! behind js/xslt-polyfill.mjs, hand-written glue over these raw exports
//! (no binding generator), as tools/js-run.mjs answers the kernel's host.
//!
//! The page hands text in, as Blink and WebKit hand libxslt text (cl
//! plan-0619 s1-surface.txt, part 3): `pf_compile' a stylesheet's text at its
//! URL, `pf_transform' a source's text at its URL with string parameters.
//! The result comes back two ways, both read by the glue IN PLACE through
//! typed-array views on this module's memory (`pf_out', `pf_out_len'): the
//! serialized text (DOMParser's input), and COLUMNS — the result tree as
//! the CL engine's piece document lays it out (src/dom/piece.lisp: one
//! record per node in document order, parallel arrays of kind, parent, name
//! id and a content slice; one name table), so the DOM is built from the
//! records without re-parsing text (the browser embassy, decision 1104).
//!
//! LOADS. xsl:import, xsl:include and document() ask the page through ONE
//! synchronous import, `xslt_polyfill.load(kind, uri)', answered as
//! xdm_host's resolver is (the bytes STAGED and copied by `load_take', a
//! refusal -(m + 1)); the page's loader decides same-origin and policy. A
//! refused document() is no node under the browser profile (cl plan-0628),
//! which every transform here runs under.
//!
//! RECURSION. The page's bound is the kernel's (xdm::host::PAGE_RECURSION)
//! unless the page sets its own (`pf_set_recursion_bound'; cl plan-0627,
//! decision 1075): this module installs a host that answers the page's
//! bound and hands every other hook to the target's own host.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;
use weft_xpath_ir::ctx::{DocSource, Dyn};
use weft_xpath_ir::xslt::Stylesheet;
use weft_xpath_ir::xslt::transform::{run, strip, Invocation};
use weft_xpath_ir::xslt::{compile_text, Resources};
use xdm::arena::TreeArena;
use xdm::host::{Host, Moment, Now};
use xdm::rt::Item;
use xdm::{Document, NodeKind, NodeRef};

/// What the page's loader is asked for (its first argument).
const LOAD_MODULE: u32 = 1;
const LOAD_DOCUMENT: u32 = 2;
/// An external entity or DTD subset a module or a document names (cl
/// plan-0699).
const LOAD_ENTITY: u32 = 3;

#[cfg(all(target_family = "wasm", target_os = "unknown"))]
mod page {
    #[link(wasm_import_module = "xslt_polyfill")]
    extern "C" {
        fn load(kind: u32, uri: *const u8, len: usize) -> isize;
        fn load_take(into: *mut u8);
    }

    /// The page's answer for URI: its bytes, or its refusal's reason.
    pub fn fetch(kind: u32, uri: &str) -> Result<Vec<u8>, String> {
        let n = unsafe { load(kind, uri.as_ptr(), uri.len()) };
        let take = |n: usize| {
            let mut v = vec![0u8; n];
            unsafe { load_take(v.as_mut_ptr()) };
            v
        };
        match n {
            n if n >= 0 => Ok(take(n as usize)),
            -1 => Err("the page refused it".into()),
            n => Err(String::from_utf8_lossy(&take((-n - 1) as usize)).into_owned()),
        }
    }
}

#[cfg(not(all(target_family = "wasm", target_os = "unknown")))]
mod page {
    /// Off a page (the native and WASI builds, which the green tiers
    /// compile): a file URI's file, nothing else.
    pub fn fetch(_kind: u32, uri: &str) -> Result<Vec<u8>, String> {
        let path = uri.strip_prefix("file://").ok_or_else(|| format!("not a file URI: {uri}"))?;
        std::fs::read(path).map_err(|e| e.to_string())
    }
}

/// The page's host: its own recursion bound (None: the target host's),
/// every other hook the target's.
struct PageHost {
    bound: Option<Option<usize>>,
}

impl Host for PageHost {
    fn read(&self, location: &str) -> Result<Vec<u8>, String> {
        xdm::host::target_host().read(location)
    }
    fn canonical(&self, location: &str) -> Option<String> {
        xdm::host::target_host().canonical(location)
    }
    fn now(&self) -> Now {
        xdm::host::target_host().now()
    }
    fn elapsed(&self) -> Moment {
        xdm::host::target_host().elapsed()
    }
    fn var(&self, name: &str) -> Option<String> {
        xdm::host::target_host().var(name)
    }
    fn deep(&self, name: &str, bytes: usize, body: &mut (dyn FnMut(bool) + Send)) -> std::thread::Result<()> {
        xdm::host::target_host().deep(name, bytes, body)
    }
    fn descent_bound(&self) -> Option<usize> {
        xdm::host::target_host().descent_bound()
    }
    fn recursion_bound(&self) -> Option<usize> {
        match self.bound {
            Some(b) => b,
            None => xdm::host::target_host().recursion_bound(),
        }
    }
}

/// The modules a compilation reads, through the page's loader.
struct Modules;

impl Resources for Modules {
    fn read(&self, uri: &str) -> Option<Vec<u8>> {
        page::fetch(LOAD_MODULE, uri).ok()
    }
    fn entity(&self, uri: &str) -> Option<Vec<u8>> {
        page::fetch(LOAD_ENTITY, uri).ok()
    }
}

/// The documents one transform reads: the stylesheet's own text at its URL
/// (document('')), the rest through the page's loader, each kept until
/// the transform returns.
struct Documents {
    known: HashMap<String, Box<[u8]>>,
    fetched: RefCell<Vec<Box<[u8]>>>,
    loads: bool,
}

impl DocSource for Documents {
    fn path_of(&self, uri: &str) -> Option<String> {
        Some(uri.to_string())
    }
    fn bytes(&self, path: &str) -> Option<&[u8]> {
        if let Some(b) = self.known.get(path) {
            return Some(b);
        }
        if !self.loads {
            return None;
        }
        let b = page::fetch(LOAD_DOCUMENT, path).ok()?.into_boxed_slice();
        let at: *const [u8] = &*b;
        self.fetched.borrow_mut().push(b);
        // SAFETY: the box just pushed keeps its bytes at `at', unmoved (a
        // box's contents never move), until the Documents is dropped:
        // nothing removes from `fetched'; the borrow is tied to &self
        Some(unsafe { &*at })
    }
    fn entity(&self, uri: &str) -> Option<Vec<u8>> {
        self.loads.then(|| page::fetch(LOAD_ENTITY, uri).ok()).flatten()
    }
    fn uri_of(&self, path: &str) -> String {
        path.to_string()
    }
}

/// One transform's outputs, read by the page in place (`pf_out').
#[derive(Default)]
struct Out {
    error: Vec<u8>,
    text: Vec<u8>,
    method: Vec<u8>,
    encoding: Vec<u8>,
    media_type: Vec<u8>,
    // "1" when the output method is XSLT 3.0 §26's default (no xsl:output named
    // one): Blink parses such a fragment's text as html in an html page
    method_by_default: Vec<u8>,
    // the columns (H2): one record per node, document order
    kinds: Vec<u8>,
    parents: Vec<i32>,
    names: Vec<i32>,
    offs: Vec<i32>,
    lens: Vec<i32>,
    // the strings, UTF-8; every offset and length counts UTF-16 units of
    // their decoding, so the page decodes once and slices
    strings: Vec<u8>,
    // per name: prefix, local, namespace as (offset, length), -1 none
    name_table: Vec<i32>,
    // the secondary results (cl plan-0690), when asked for: per
    // xsl:result-document with an href, `href NUL method NUL text NUL',
    // the text serialized as the principal's is (UTF-8, no declaration)
    secondary: Vec<u8>,
}

thread_local! {
    static SHEETS: RefCell<Vec<Option<(Arc<Stylesheet>, String, String)>>> = const { RefCell::new(Vec::new()) };
    static OUT: RefCell<Out> = RefCell::new(Out::default());
    static BOUND: RefCell<Option<Option<usize>>> = const { RefCell::new(None) };
}

fn host() -> Arc<dyn Host> {
    Arc::new(PageHost { bound: BOUND.with(|b| *b.borrow()) })
}

unsafe fn text_at<'a>(p: *const u8, n: usize) -> &'a str {
    if n == 0 {
        return "";
    }
    std::str::from_utf8(std::slice::from_raw_parts(p, n)).unwrap_or("")
}

fn fail(code: &str, message: &str) -> i32 {
    OUT.with(|o| {
        let mut o = o.borrow_mut();
        *o = Out::default();
        o.error = format!("{code}\t{message}").into_bytes();
    });
    0
}

/// N bytes of this module's memory for the page to write into.
#[no_mangle]
pub extern "C" fn pf_alloc(n: usize) -> *mut u8 {
    let mut v = Vec::<u8>::with_capacity(n.max(1));
    let p = v.as_mut_ptr();
    std::mem::forget(v);
    p
}

/// What `pf_alloc' gave, given back.
#[no_mangle]
pub unsafe extern "C" fn pf_free(p: *mut u8, n: usize) {
    drop(Vec::from_raw_parts(p, 0, n.max(1)));
}

/// The page's recursion bound: N calls deep (N > 0), none at all (0; the
/// page's stack the only limit — for measuring), or the kernel's (N < 0).
#[no_mangle]
pub extern "C" fn pf_set_recursion_bound(n: i32) {
    BOUND.with(|b| *b.borrow_mut() = if n < 0 { None } else if n == 0 { Some(None) } else { Some(Some(n as usize)) });
}

/// The stylesheet whose text is at P (N bytes) compiled at the URL at B
/// (M bytes): its handle (> 0), or 0 with the error at `pf_out(0)'.
#[no_mangle]
pub unsafe extern "C" fn pf_compile(p: *const u8, n: usize, b: *const u8, m: usize) -> i32 {
    let (text, base) = (text_at(p, n).to_string(), text_at(b, m).to_string());
    let r = xdm::host::with_host(host(), || compile_text(&text, &base, &Modules));
    match r {
        Ok(sheet) => SHEETS.with(|s| {
            let mut s = s.borrow_mut();
            s.push(Some((sheet, text, base)));
            s.len() as i32
        }),
        Err(e) => fail(&e.code, &e.message),
    }
}

/// The stylesheet at handle H dropped.
#[no_mangle]
pub extern "C" fn pf_release(h: i32) {
    SHEETS.with(|s| {
        if let Some(slot) = s.borrow_mut().get_mut((h - 1) as usize) {
            *slot = None;
        }
    });
}

/// FLAGS of `pf_transform'.
const WANT_TEXT: u32 = 1;
const WANT_COLUMNS: u32 = 2;
const ALLOW_DOCUMENT_LOADS: u32 = 4;
const WANT_SECONDARY: u32 = 8;

/// Stylesheet H run over the source text at P (N bytes) at the URL at B (M
/// bytes) — no source when N is 0 and the stylesheet has an initial
/// template — with the parameters at Q (K bytes: name NUL value NUL ...,
/// each value an xs:untypedAtomic, as libxslt's string parameters
/// convert): 1, the outputs at `pf_out', or 0 with the error at `pf_out(0)'.
#[no_mangle]
pub unsafe extern "C" fn pf_transform(h: i32, p: *const u8, n: usize, b: *const u8, m: usize, q: *const u8, k: usize, flags: u32) -> i32 {
    let Some((sheet, sheet_text, sheet_base)) = SHEETS.with(|s| s.borrow().get((h - 1) as usize).cloned().flatten()) else {
        return fail("XTDE0040", "no such stylesheet");
    };
    let (source, base, params) = (text_at(p, n), text_at(b, m), text_at(q, k));
    let mut ps = params.split('\0');
    let mut pairs = Vec::new();
    while let (Some(name), Some(value)) = (ps.next(), ps.next()) {
        if !name.is_empty() {
            pairs.push((name.to_string(), value.to_string()));
        }
    }
    let docs = Documents { known: [(sheet_base.clone(), sheet_text.into_bytes().into_boxed_slice())].into_iter().collect(), fetched: RefCell::new(Vec::new()), loads: flags & ALLOW_DOCUMENT_LOADS != 0 };
    let r = xdm::host::with_host(host(), || -> Result<Out, xdm::XdmError> {
        let arena = TreeArena::new();
        let mut d = Dyn::empty();
        d.arena = Some(&arena);
        d.docs = Some(&docs);
        d.xsl.browser_profile.set(true);
        *d.xsl.sheet.borrow_mut() = Some(Arc::clone(&sheet));
        let source = if n == 0 {
            None
        } else {
            let doc: &Document = arena.alloc(Document::parse_at(source, base)?);
            Some(Item::Node(strip(&sheet, doc, &d).root_ref()))
        };
        let params = pairs.iter().map(|(n, v)| (n.clone(), vec![Item::Atomic(xdm::AtomicValue::untyped(v))])).collect();
        let outcome = run(&sheet, &d, Invocation { source, params, ..Invocation::default() })?;
        let tree = outcome.tree.expect("a tree");
        let mut out = Out { method: outcome.params.method.clone().into_bytes(), encoding: outcome.params.encoding.clone().unwrap_or_else(|| "UTF-8".into()).into_bytes(), media_type: outcome.params.media_type.clone().unwrap_or_default().into_bytes(), method_by_default: if outcome.output_method_by_default { b"1".to_vec() } else { b"0".to_vec() }, ..Out::default() };
        if flags & WANT_TEXT != 0 {
            // the page takes text and its encoding apart (cl plan-0619 gap
            // 10): the text is written as UTF-8 whatever the encoding says,
            // and without the XML declaration, which Blink and WebKit force
            // off before re-parsing (cl plan-0619 s1-surface.txt, part 4)
            let mut params = outcome.params.clone();
            params.encoding = Some("UTF-8".into());
            params.omit_xml_declaration = true;
            out.text = weft_xpath_ir::serfn::serialize_document_checked(&tree, &params)?.into_bytes();
        }
        if flags & WANT_COLUMNS != 0 {
            columns(&tree, &mut out);
        }
        if flags & WANT_SECONDARY != 0 {
            // cl plan-0690: the page writes each into its target (an href
            // `#id' names a page element); the href is handed over as the
            // stylesheet wrote it, unresolved
            for (href, doc, p) in &outcome.secondary {
                let mut p = p.clone();
                p.encoding = Some("UTF-8".into());
                p.omit_xml_declaration = true;
                let text = weft_xpath_ir::serfn::serialize_document_checked(doc, &p)?;
                for part in [href.as_str(), p.method.as_str(), text.as_str()] {
                    out.secondary.extend_from_slice(part.as_bytes());
                    out.secondary.push(0);
                }
            }
        }
        Ok(out)
    });
    match r {
        Ok(out) => {
            OUT.with(|o| *o.borrow_mut() = out);
            1
        }
        Err(e) => fail(&e.code, &e.message),
    }
}

/// The document whose text is at P (N bytes), at the URL at B (M bytes),
/// parsed by the kernel's reader into the columns: 1, or 0 with the error
/// at `pf_out(0)' — a page's DOMParser where the host has none (node).
#[no_mangle]
pub unsafe extern "C" fn pf_parse(p: *const u8, n: usize, b: *const u8, m: usize) -> i32 {
    let (text, base) = (text_at(p, n), text_at(b, m));
    let r = xdm::host::with_host(host(), || Document::parse_at(text, base));
    match r {
        Ok(doc) => {
            let mut out = Out::default();
            columns(&doc, &mut out);
            OUT.with(|o| *o.borrow_mut() = out);
            1
        }
        Err(e) => fail(&e.code, &e.message),
    }
}

/// Record kinds in the columns: DOM's nodeType where it has one.
const K_ELEMENT: u8 = 1;
const K_ATTRIBUTE: u8 = 2;
const K_TEXT: u8 = 3;
const K_PI: u8 = 7;
const K_COMMENT: u8 = 8;
/// A namespace declaration on its element (name: its prefix, content: its URI).
const K_NAMESPACE: u8 = 13;
/// Text whose output escaping the stylesheet disabled (XSLT 3.0 §26.2):
/// markup the page parses, as Blink's and WebKit's re-parse makes it.
const K_RAW: u8 = 14;

struct Strings<'o> {
    bytes: &'o mut Vec<u8>,
    units: i32,
}

impl Strings<'_> {
    /// S appended: its (offset, length) in UTF-16 units.
    fn put(&mut self, s: &str) -> (i32, i32) {
        let at = self.units;
        let n = s.encode_utf16().count() as i32;
        self.bytes.extend_from_slice(s.as_bytes());
        self.units += n;
        (at, n)
    }
}

/// DOC's records into OUT's columns, in document order, without recursion
/// (a result may be deeper than the page's stack: cl plan-0627 H2).
fn columns(doc: &Document, out: &mut Out) {
    let mut strings = std::mem::take(&mut out.strings);
    let mut table: Vec<i32> = Vec::new();
    let mut s = Strings { bytes: &mut strings, units: 0 };
    let mut ids: HashMap<(Option<Rc<str>>, Option<Rc<str>>, Rc<str>), i32> = HashMap::new();
    let mut name = |s: &mut Strings, prefix: Option<&Rc<str>>, local: &Rc<str>, ns: Option<&Rc<str>>| -> i32 {
        let key = (prefix.cloned(), ns.cloned(), Rc::clone(local));
        if let Some(&id) = ids.get(&key) {
            return id;
        }
        let id = (table.len() / 6) as i32;
        for part in [prefix.map(|p| &**p), Some(&**local), ns.map(|u| &**u)] {
            match part {
                Some(t) => {
                    let (o, l) = s.put(t);
                    table.extend([o, l]);
                }
                None => table.extend([-1, -1]),
            }
        }
        ids.insert(key, id);
        id
    };
    let push = |out: &mut Out, kind: u8, parent: i32, nm: i32, (o, l): (i32, i32)| {
        out.kinds.push(kind);
        out.parents.push(parent);
        out.names.push(nm);
        out.offs.push(o);
        out.lens.push(l);
        (out.kinds.len() - 1) as i32
    };
    // the bindings in scope at each element record: a result element carries
    // every binding in scope as its own, and a declaration is written only
    // where it differs from the parent's, as a serializer writes it
    type Scope = Rc<Vec<(Rc<str>, Rc<str>)>>;
    let mut scopes: HashMap<i32, Scope> = HashMap::new();
    let empty: Scope = Rc::new(Vec::new());
    let mut stack: Vec<(NodeRef, i32)> = doc.root_ref().children().map(|c| (c, -1)).collect();
    stack.reverse();
    while let Some((node, parent)) = stack.pop() {
        match node.kind() {
            NodeKind::Element => {
                let q = node.name().expect("named");
                let nm = name(&mut s, q.prefix.as_ref(), &q.local, q.namespace.as_ref());
                let me = push(out, K_ELEMENT, parent, nm, (0, 0));
                let above = scopes.get(&parent).cloned().unwrap_or_else(|| Rc::clone(&empty));
                let mut mine: Option<Vec<(Rc<str>, Rc<str>)>> = None;
                // the element's own binding first, as the serializer writes it
                let own = q.prefix.as_deref().unwrap_or("");
                let mut decls: Vec<&(Rc<str>, Rc<str>)> = node.namespace_declarations().iter().collect();
                decls.sort_by_key(|(p, _)| &**p != own);
                for (prefix, uri) in decls {
                    if &**prefix == "xml" || above.iter().any(|(p, u)| p == prefix && u == uri) {
                        continue;
                    }
                    let local: Rc<str> = Rc::clone(prefix);
                    let nm = name(&mut s, None, &local, None);
                    let c = s.put(uri);
                    push(out, K_NAMESPACE, me, nm, c);
                    let m = mine.get_or_insert_with(|| (*above).clone());
                    m.retain(|(p, _)| p != prefix);
                    m.push((Rc::clone(prefix), Rc::clone(uri)));
                }
                scopes.insert(me, mine.map(Rc::new).unwrap_or(above));
                for a in node.attributes() {
                    let q = a.name().expect("named");
                    let nm = name(&mut s, q.prefix.as_ref(), &q.local, q.namespace.as_ref());
                    let c = s.put(a.value().unwrap_or(""));
                    push(out, K_ATTRIBUTE, me, nm, c);
                }
                let mut kids: Vec<(NodeRef, i32)> = node.children().map(|c| (c, me)).collect();
                kids.reverse();
                stack.extend(kids);
            }
            NodeKind::Text => {
                let text = node.value().unwrap_or("");
                let mut at = 0;
                for (start, end) in node.escaping_disabled() {
                    if start > at {
                        let c = s.put(&text[at..start]);
                        push(out, K_TEXT, parent, -1, c);
                    }
                    let c = s.put(&text[start..end]);
                    push(out, K_RAW, parent, -1, c);
                    at = end;
                }
                if at < text.len() || text.is_empty() {
                    let c = s.put(&text[at..]);
                    push(out, K_TEXT, parent, -1, c);
                }
            }
            NodeKind::Comment => {
                let c = s.put(node.value().unwrap_or(""));
                push(out, K_COMMENT, parent, -1, c);
            }
            NodeKind::ProcessingInstruction => {
                let q = node.name().expect("named");
                let nm = name(&mut s, None, &q.local, None);
                let c = s.put(node.value().unwrap_or(""));
                push(out, K_PI, parent, nm, c);
            }
            _ => {}
        }
    }
    out.strings = strings;
    out.name_table = table;
}

fn bytes_of<T>(v: &[T]) -> (*const u8, usize) {
    (v.as_ptr() as *const u8, std::mem::size_of_val(v))
}

fn out_at(which: u32) -> (*const u8, usize) {
    OUT.with(|o| {
        let o = o.borrow();
        match which {
            0 => bytes_of(&o.error),
            1 => bytes_of(&o.text),
            2 => bytes_of(&o.method),
            3 => bytes_of(&o.encoding),
            4 => bytes_of(&o.media_type),
            5 => bytes_of(&o.kinds),
            6 => bytes_of(&o.parents),
            7 => bytes_of(&o.names),
            8 => bytes_of(&o.offs),
            9 => bytes_of(&o.lens),
            10 => bytes_of(&o.strings),
            11 => bytes_of(&o.name_table),
            12 => bytes_of(&o.method_by_default),
            13 => bytes_of(&o.secondary),
            _ => (std::ptr::null(), 0),
        }
    })
}

/// Where output WHICH lies in this module's memory (the page views it in
/// place, until the next call): 0 the error (code TAB message), 1 the
/// serialized text, 2 the output method, 3 the encoding, 4 the media
/// type; the columns 5 kinds (u8), 6 parents, 7 names, 8 offsets, 9
/// lengths (i32 each), 10 the strings (UTF-8), 11 the name table (i32);
/// 12 "1" when the output method is the default one, else "0"; 13 the
/// secondary results, `href NUL method NUL text NUL' each (cl plan-0690).
#[no_mangle]
pub extern "C" fn pf_out(which: u32) -> *const u8 {
    out_at(which).0
}

/// Output WHICH's length in bytes.
#[no_mangle]
pub extern "C" fn pf_out_len(which: u32) -> usize {
    out_at(which).1
}

/// The outputs dropped.
#[no_mangle]
pub extern "C" fn pf_clear() {
    OUT.with(|o| *o.borrow_mut() = Out::default());
}
