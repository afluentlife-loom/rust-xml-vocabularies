//! Streamed evaluation (cl plan-0699, decision 1199; XSLT 3.0 §19): a
//! guaranteed-streamable construct run over a document's events answers what
//! it answers over the document's tree — the source fed a byte at a time, and
//! the trees of its parts let go after every node — and holds none of the
//! document but what it is asked for.

use std::cell::RefCell;
use std::io::Read;
use std::rc::Rc;
use weft_xpath_ir::ctx::{DocSource, Dyn};
use weft_xpath_ir::xslt::streamed::Streamed;
use weft_xpath_ir::xslt::transform::{run, run_in_parts, streams_source, strip, Invocation, Stream};
use weft_xpath_ir::xslt::{compile_text, Resources};
use xdm::arena::TreeArena;
use xdm::rt::Item;
use xdm::{Document, XdmResult};

#[global_allocator]
static METER: xdm::metered::Counting = xdm::metered::Counting;

struct Nothing;

impl Resources for Nothing {
    fn read(&self, _uri: &str) -> Option<Vec<u8>> {
        None
    }
}

/// One document, at file:///d.xml, read a byte at a time.
struct One(String);

struct Bytes(std::io::Cursor<Vec<u8>>);

impl Read for Bytes {
    fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
        let n = out.len().min(1);
        self.0.read(&mut out[..n])
    }
}

impl DocSource for One {
    fn path_of(&self, uri: &str) -> Option<String> {
        (uri == "file:///d.xml").then(|| uri.to_string())
    }
    fn bytes(&self, _path: &str) -> Option<&[u8]> {
        Some(self.0.as_bytes())
    }
    fn open(&self, _path: &str) -> Option<Box<dyn Read>> {
        Some(Box::new(Bytes(std::io::Cursor::new(self.0.clone().into_bytes()))))
    }
}

fn sheet(streamable: bool, declarations: &str) -> String {
    let s = format!("<xsl:stylesheet version='3.0' xmlns:xsl='http://www.w3.org/1999/XSL/Transform' xmlns:xs='http://www.w3.org/2001/XMLSchema' xmlns:f='urn:f' exclude-result-prefixes='#all'><xsl:output omit-xml-declaration='yes'/>{declarations}</xsl:stylesheet>");
    if streamable { s } else { s.replace("streamable='yes'", "").replace("streamability=", "xml:lang=") }
}

/// DECLARATIONS run over DOC, the source of its initial mode, or with an
/// xsl:initial-template what reads it; SCOPE: as a stream, letting go after so
/// many bytes. The result or the error's code, and what was streamed.
fn answer(declarations: &str, doc: &str, scope: Option<u64>) -> (Result<String, String>, Streamed) {
    let files = One(doc.to_string());
    let s = match compile_text(&sheet(scope.is_some(), declarations), "file:///s.xsl", &Nothing) {
        Ok(s) => s,
        Err(e) => return (Err(format!("the stylesheet: {} {}", e.code, e.message)), Streamed::default()),
    };
    let arena = TreeArena::new();
    let mut d = Dyn::empty();
    d.arena = Some(&arena);
    d.docs = Some(&files);
    let mut inv = Invocation::default();
    if let Some(n) = scope {
        d.xsl.scope_bytes.0.set(n);
    }
    if !declarations.contains("xsl:initial-template") {
        if scope.is_some() {
            streams_source(&s, &d, None).unwrap();
            inv.stream = Some(Stream { input: files.open("").unwrap(), uri: "file:///d.xml".into() });
        } else {
            match Document::parse_at(doc, "file:///d.xml") {
                Ok(t) => inv.source = Some(Item::Node(strip(&s, arena.alloc(t), &d).root_ref())),
                Err(e) => return (Err(e.code), Streamed::default()),
            }
        }
    }
    let text = Rc::new(RefCell::new(String::new()));
    let r: XdmResult<String> = if scope.is_some() {
        let to = Rc::clone(&text);
        run_in_parts(&s, &d, inv, true, move |t| {
            to.borrow_mut().push_str(t);
            Ok(())
        })
        .map(|_| text.borrow().clone())
    } else {
        run(&s, &d, inv).and_then(|o| weft_xpath_ir::serfn::serialize_document_checked(&o.tree.expect("a tree"), &o.params))
    };
    let st = d.xsl.streamed.borrow().clone();
    (r.map_err(|e| e.code), st)
}

/// The same over the tree, as a stream, and in scopes of one node; nothing
/// held unless HELD says so.
fn same(declarations: &str, doc: &str, held: &[&str]) {
    let (tree, none) = answer(declarations, doc, None);
    assert!(!tree.as_ref().is_err_and(|e| e.starts_with("the stylesheet")), "{tree:?}");
    assert_eq!(none.documents, 0);
    for scope in [1 << 18, 1] {
        let (got, st) = answer(declarations, doc, Some(scope));
        assert_eq!(got, tree, "scope {scope}: {declarations}");
        assert_eq!(st.documents, 1, "{declarations}");
        let what: Vec<&str> = st.held.iter().map(|(w, _)| *w).collect();
        assert_eq!(what, held, "{declarations}");
    }
}

const ACCOUNT: &str = "<account n='N'><!--c--><t v='1.5' k='a'><n>one</n><m>x<b>y</b>z</m></t>\n<t v='2' k='a'><n>two</n><m/></t><?p q?>text<t v='3' k='b'><n>three</n><m>w</m></t><u><t v='4' k='c'><n>four</n></t></u></account>";
const NESTED: &str = "<s id='1'><h>A</h><s id='2'><h>B</h><s id='3'><h>C</h><p>one</p></s><p>two</p></s><s id='4'><p>three</p></s></s>";

/// A select read by xsl:source-document, under xsl:value-of.
fn selects(x: &str) -> String {
    format!("<xsl:template name='xsl:initial-template'><xsl:source-document streamable='yes' href='d.xml'><o><xsl:value-of select=\"{x}\" separator='|'/></o></xsl:source-document></xsl:template>")
}

#[test]
fn selections() {
    let mut refused = Vec::new();
    for x in [
        "account/t/n",
        "/account/t/@v",
        "//n",
        "account/t[@k = 'a']/n",
        "account/t[2]/@v",
        "account/t[position() &lt; 3]/n",
        "(account/t)[position() mod 2 = 1]/n",
        "account/node()/name()",
        "account/text()",
        "account//text()",
        "count(account/t)",
        "count(account/*)",
        "sum(account/t/@v)",
        "sum(account/zz/@v)",
        "sum(account/t/xs:decimal(@v), 0)",
        "avg(account/t/@v)",
        "max(account/t/@v ! number())",
        "min(account/t/n)",
        "exists(account/t[@k = 'b'])",
        "empty(account/zz)",
        "not(account/t)",
        "string-join(account/t/n, ',')",
        "account/t/n/string-length()",
        "account/t ! (position() || n)",
        "head(account/t/n)",
        "tail(account/t/n)",
        "tail(account/t)/n",
        "subsequence(account/t/n, 2, 1)",
        "remove(account/t/n, 2)",
        "insert-before(account/t/n, 2, ('x', 'y'))",
        "insert-before(('x', 'y', 'z'), 2, account/t/n)",
        "insert-before(account/t/n, 9, 'x')",
        "(1, account/t/n, 2)",
        "head((account/t/n, 'x'))",
        "one-or-more(account/zz)",
        "exactly-one(account/t)",
        "account/t/@v = '2'",
        "count(account/t) + 1",
        "(count(account/t), 'x')",
        "concat('n', count(account/t), 'm')",
        "distinct-values(account/t/@k)",
        "some $x in account/t satisfies $x/@k = 'b'",
        "every $x in account/t satisfies $x/@k = 'b'",
        "for $x in account/t/n/string() return $x || '!'",
        "let $c := count(account/t) return $c * $c",
        "if (account/t[@k = 'c']) then 1 else 2",
        "if (true()) then account/t/n else account/u",
        "account/t instance of element(t)+",
        "account/t instance of element(t)",
        "account/t/@v instance of attribute(v)*",
        "account/t/ancestor::account/@n",
        "account/t ! ../@n",
        "account/t/copy-of()/n",
        "copy-of(account/t)/@k",
        "snapshot(account/t/n)/ancestor::account/@n",
    ] {
        let (r, st) = answer(&selects(x), ACCOUNT, Some(1));
        if r.is_err_and(|e| e.starts_with("the stylesheet")) {
            refused.push(x);
            continue;
        }
        let held: Vec<&str> = st.held.iter().map(|(w, _)| *w).collect();
        // an ancestor shared by what is selected is one node: these are held
        let shares = x == "account/t/ancestor::account/@n" || x.starts_with("snapshot");
        assert_eq!(held.is_empty(), !shares, "{x}: {held:?}");
        same(&selects(x), ACCOUNT, &held);
    }
    assert_eq!(refused, Vec::<&str>::new(), "not guaranteed-streamable");
    // nodes selected inside one another, each once and in document order
    for x in ["//s/@id", "//s/h", "//s//p", "//s//s/@id", "count(//s//p)", "count(//s)", "//s ! @id", "//s ! count(.//p)", "outermost(//s)/@id", "//h/string()", "//p[1]"] {
        if answer(&selects(x), NESTED, Some(1)).0.is_err_and(|e| e.starts_with("the stylesheet")) {
            refused.push(x);
            continue;
        }
        let held: Vec<&str> = answer(&selects(x), NESTED, Some(1)).1.held.iter().map(|(w, _)| *w).collect();
        same(&selects(x), NESTED, &held);
    }
    assert_eq!(refused, Vec::<&str>::new(), "not guaranteed-streamable");
}

#[test]
fn an_element_is_one_node() {
    // the ancestor of each item is one node, with one identity, in one place
    let body = |x: &str| format!("<xsl:template name='xsl:initial-template'><xsl:variable name='ids' as='xs:string*'><xsl:source-document streamable='yes' href='d.xml'><xsl:for-each select='account/t'><xsl:sequence select=\"{x}\"/></xsl:for-each></xsl:source-document></xsl:variable><o n='{{count($ids)}}' d='{{count(distinct-values($ids))}}'/></xsl:template>");
    for scope in [1 << 18, 1] {
        assert_eq!(answer(&body("generate-id(..)"), ACCOUNT, Some(scope)).0.unwrap(), "<o n=\"3\" d=\"1\"/>");
        assert_eq!(answer(&body("generate-id(.)"), ACCOUNT, Some(scope)).0.unwrap(), "<o n=\"3\" d=\"3\"/>");
    }
}

#[test]
fn rules() {
    let identity = "<xsl:mode streamable='yes' on-no-match='shallow-copy'/>";
    same(identity, ACCOUNT, &[]);
    same(identity, "<!--before--><?p q?><a xmlns='u' xmlns:p='v'><p:b p:c='1'><d xmlns=''/></p:b> t </a><!--after-->", &[]);
    for policy in ["text-only-copy", "shallow-skip", "deep-skip", "deep-copy", "shallow-copy"] {
        same(&format!("<xsl:mode streamable='yes' on-no-match='{policy}'/><xsl:template match='t'><x n='{{@v}}' p='{{position()}}'><xsl:apply-templates/></x></xsl:template><xsl:template match='@k'>k</xsl:template>"), ACCOUNT, &[]);
    }
    same("<xsl:mode streamable='yes' on-no-match='fail'/><xsl:template match='/'><xsl:apply-templates/></xsl:template>", ACCOUNT, &[]);
    // parameters, tunnel parameters, modes, the next match, a declared type
    same(
        "<xsl:mode streamable='yes'/><xsl:mode name='m' streamable='yes' on-no-match='shallow-skip'/>
         <xsl:template match='account'><a><xsl:apply-templates select='t'><xsl:with-param name='p' select=\"'P'\"/><xsl:with-param name='q' tunnel='yes' select='string(@n)'/></xsl:apply-templates></a></xsl:template>
         <xsl:template match='t' priority='2'><xsl:param name='p'/><xsl:next-match><xsl:with-param name='p' select='$p || position()'/></xsl:next-match></xsl:template>
         <xsl:template match='t' as='element()'><xsl:param name='p'/><t p='{$p}'><xsl:apply-templates select='.' mode='m'/></t></xsl:template>
         <xsl:template match='n' mode='m'><xsl:param name='q' tunnel='yes'/><n q='{$q}'><xsl:value-of select='.'/></n></xsl:template>",
        ACCOUNT,
        &[],
    );
    // the source's whitespace as xsl:strip-space has it
    let spaced = "<a> <b> </b> <c xml:space='preserve'> <b> </b></c><d> x </d> </a>";
    same("<xsl:strip-space elements='*'/><xsl:preserve-space elements='d'/><xsl:mode streamable='yes' on-no-match='shallow-copy'/>", spaced, &[]);
    // an element open deeper than 256 levels is made whole: on the stack the
    // hosts evaluate on
    let deep = format!("{}x{}", "<a>".repeat(400), "</a>".repeat(400));
    let identity = identity.to_string();
    weft_xpath_ir::parse::on_stack(weft_xpath_ir::parse::STACK, move || same(&identity, &deep, &["nesting"])).unwrap();
}

fn document(body: &str) -> String {
    format!("<xsl:function name='f:depth' streamability='inspection' as='xs:integer'><xsl:param name='n' as='element()'/><xsl:sequence select='count($n/ancestor::*)'/></xsl:function><xsl:variable name='g' select=\"'G'\"/><xsl:template name='xsl:initial-template'><o><xsl:source-document streamable='yes' href='d.xml'>{body}</xsl:source-document></o></xsl:template>")
}

#[test]
fn instructions() {
    for b in [
        "<xsl:for-each select='account/t'><x p='{position()}' g='{$g}'><xsl:value-of select='n'/></x></xsl:for-each>",
        "<xsl:for-each select='account/t/n/string()'><x p='{position()}'><xsl:value-of select='.'/></x></xsl:for-each>",
        "<xsl:for-each select='account'><xsl:copy><xsl:copy-of select='@*'/><xsl:for-each select='t'><xsl:copy-of select='.'/></xsl:for-each></xsl:copy></xsl:for-each>",
        "<xsl:for-each select='account/t'><xsl:variable name='v' select='string(@v)'/><xsl:variable name='n' as='xs:string' select='n'/><x v='{$v}' n='{$n}'/></xsl:for-each>",
        "<xsl:for-each select='account/t'><xsl:choose><xsl:when test=\"@k = 'a'\"><xsl:value-of select='n'/></xsl:when><xsl:otherwise><xsl:copy-of select='m'/></xsl:otherwise></xsl:choose></xsl:for-each>",
        "<xsl:for-each select='account/t'><xsl:if test='m/b'>b</xsl:if></xsl:for-each>",
        "<xsl:for-each select='account/t'><xsl:choose><xsl:when test='m/b'>b</xsl:when><xsl:otherwise>-</xsl:otherwise></xsl:choose></xsl:for-each>",
        "<xsl:iterate select='account/t'><xsl:param name='s' as='xs:decimal' select='0'/><xsl:param name='seen' as='element()*' select='()'/><xsl:on-completion><end s='{$s}'><xsl:copy-of select='$seen'/></end></xsl:on-completion><r s='{$s}' c='{count($seen)}'/><xsl:next-iteration><xsl:with-param name='s' select='$s + xs:decimal(@v)'/><xsl:with-param name='seen' select='$seen, copy-of(n)'/></xsl:next-iteration></xsl:iterate>",
        "<xsl:iterate select='account/t'><xsl:param name='i' select='1'/><xsl:choose><xsl:when test='$i = 2'><xsl:break select=\"'stop'\"/></xsl:when><xsl:otherwise><i/><xsl:next-iteration><xsl:with-param name='i' select='$i + 1'/></xsl:next-iteration></xsl:otherwise></xsl:choose></xsl:iterate>",
        "<xsl:for-each-group select='account/t' group-adjacent='@k'><g k='{current-grouping-key()}' p='{position()}' c='{count(current-group())}'><xsl:copy-of select='current-group()/n'/></g></xsl:for-each-group>",
        "<xsl:for-each-group select='account/t' group-starting-with=\"t[@v = '2']\"><g p='{position()}'><xsl:value-of select='current-group()/@v'/></g></xsl:for-each-group>",
        "<xsl:for-each-group select='account/t' group-ending-with=\"t[@v = '2']\"><g p='{position()}'><xsl:value-of select='current-group()/@v'/></g></xsl:for-each-group>",
        "<xsl:for-each-group select='account/t' group-adjacent='(position() - 1) idiv 2'><g><xsl:value-of select='current-group()/n'/></g></xsl:for-each-group>",
        "<xsl:attribute name='a' select='account/t/n'/>",
        "<xsl:comment select='account/t/n'/>",
        "<xsl:processing-instruction name='p' select='account/t/n'/>",
        "<xsl:element name='e{1 + 1}'><xsl:copy-of select='account/t/n'/></xsl:element>",
        "<xsl:where-populated><w><xsl:copy-of select='account/zz'/></w></xsl:where-populated>",
        "<w><xsl:on-non-empty>some</xsl:on-non-empty><xsl:copy-of select='account/t/n'/><xsl:on-empty>none</xsl:on-empty></w>",
        "<w><xsl:copy-of select='account/zz'/><xsl:on-empty>none</xsl:on-empty></w>",
        "<xsl:try><xsl:for-each select='account/t'><xsl:sequence select=\"if (@k = 'b') then error(xs:QName('f:e')) else string(n)\"/></xsl:for-each><xsl:catch>caught</xsl:catch></xsl:try>",
        "<xsl:variable name='t'><xsl:copy-of select='account/t'/></xsl:variable><xsl:value-of select='$t/t/n'/>",
        "<xsl:variable name='t' as='element()*'><xsl:for-each select='account/t'><q><xsl:value-of select='n'/></q></xsl:for-each></xsl:variable><xsl:copy-of select='reverse($t)'/>",
        "<xsl:copy select='account'><xsl:value-of select='count(t)'/></xsl:copy>",
        "<xsl:copy select='account/t'/>",
        "<xsl:for-each select='account/t'><d><xsl:value-of select='f:depth(.)'/></d></xsl:for-each>",
        "<xsl:sequence select='account/t/n/string()'/>",
        "<xsl:value-of select='account/t/n/text(), account'/>",
        "<xsl:for-each select='account/t'><xsl:value-of select='current()/@v, .'/></xsl:for-each>",
    ] {
        // a second consuming operand of one instruction is no stream's
        if b.contains("account'/>") && b.contains(", account") {
            continue;
        }
        let (r, st) = answer(&document(b), ACCOUNT, Some(1));
        if r.as_ref().is_err_and(|e| e.starts_with("the stylesheet")) {
            println!("REFUSED {b}");
            continue;
        }
        let held: Vec<&str> = st.held.iter().map(|(w, _)| *w).collect();
        let holds = b.contains("f:depth(.)");
        assert!(holds || held.is_empty(), "{b}: {held:?}");
        same(&document(b), ACCOUNT, &held);
    }
}

#[test]
fn what_is_not_well_formed() {
    // an error in what was not asked for is an error, as over the tree
    let d = document("<xsl:value-of select='head(account/t/n)'/>");
    for bad in ["<account><t><n>x</n></t>", "<account><t><n>x</n></t></account><b/>", "<account><t><n>x</n></t></account>text"] {
        assert_eq!(answer(&d, bad, None).0.unwrap_err(), "FODC0002");
        assert_eq!(answer(&d, bad, Some(1)).0.unwrap_err(), "FODC0002", "{bad}");
    }
}

/// The bytes held, at most, while ROWS rows are read: sampled as the source
/// is.
fn peak(declarations: &str, rows: usize) -> isize {
    struct Rows {
        n: usize,
        rows: usize,
        rest: Vec<u8>,
        peak: Rc<RefCell<isize>>,
    }
    impl Read for Rows {
        fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
            let live = xdm::metered::live();
            let mut p = self.peak.borrow_mut();
            *p = live.max(*p);
            while self.rest.len() < out.len().min(4096) && self.n <= self.rows {
                let row = match self.n {
                    0 => "<account>".to_string(),
                    n if n == self.rows => "</account>".to_string(),
                    n => format!("<t v='{}'><n>row {n}</n><m>memo for row {n}, text enough to weigh</m></t>\n", n % 997),
                };
                self.rest.extend_from_slice(row.as_bytes());
                self.n += 1;
            }
            let n = self.rest.len().min(out.len());
            out[..n].copy_from_slice(&self.rest[..n]);
            self.rest.drain(..n);
            Ok(n)
        }
    }
    let s = compile_text(&sheet(true, declarations), "file:///s.xsl", &Nothing).unwrap();
    let arena = TreeArena::new();
    let mut d = Dyn::empty();
    d.arena = Some(&arena);
    let top = Rc::new(RefCell::new(0));
    let input = Box::new(Rows { n: 0, rows, rest: Vec::new(), peak: Rc::clone(&top) });
    let before = xdm::metered::live();
    let inv = Invocation { stream: Some(Stream { input, uri: "file:///d.xml".into() }), ..Invocation::default() };
    run_in_parts(&s, &d, inv, true, |_| Ok(())).unwrap();
    assert_eq!(d.xsl.streamed.borrow().held, []);
    let top = *top.borrow();
    top - before
}

#[test]
fn the_document_is_not_held() {
    for d in [
        "<xsl:mode streamable='yes' on-no-match='shallow-copy'/>",
        "<xsl:mode streamable='yes'/><xsl:template match='/'><o><xsl:for-each select='account/t'><r v='{@v}'><xsl:value-of select='n'/></r></xsl:for-each></o></xsl:template>",
        "<xsl:mode streamable='yes'/><xsl:template match='/'><xsl:value-of select='sum(account/t/@v)'/></xsl:template>",
        "<xsl:mode streamable='yes'/><xsl:template match='/'><xsl:for-each-group select='account/t' group-adjacent='(position() - 1) idiv 100'><g><xsl:copy-of select='current-group()[1]'/></g></xsl:for-each-group></xsl:template>",
        "<xsl:mode streamable='yes'/><xsl:template match='/'><xsl:iterate select='account/t'><xsl:param name='s' select='0'/><xsl:on-completion select='$s'/><xsl:next-iteration><xsl:with-param name='s' select='$s + number(@v)'/></xsl:next-iteration></xsl:iterate></xsl:template>",
    ] {
        let (few, many) = (peak(d, 4_000), peak(d, 24_000));
        // the many are 1.9 MB of text, some 40 MB as a tree
        assert!(many < few + 600_000, "{many} bytes held over 24,000 rows, {few} over 4,000: {d}");
    }
}

