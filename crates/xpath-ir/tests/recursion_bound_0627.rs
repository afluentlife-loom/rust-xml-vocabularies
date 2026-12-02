//! cl plan-0627 (decision 1057; cl plan-0619 F7): THE RECURSION BOUND,
//! held by cells (behind `xslt', in every tier's `--features xslt' set:
//! natively, on wasm32-wasip1 and on a page's wasm32-unknown-unknown).
//!
//! Until cl plan-0627 route A bounded no recursion: xsltmark's dbtail (one
//! template level a row) over 10,000 rows overflowed an 8 MB thread and
//! aborted the process, and trapped node's RangeError on a page, where
//! libxslt raises an error at xsltMaxDepth. Now every door a recursion
//! without end passes — a template's body (exec::invoke), the built-in
//! rule (exec::apply_one), a declared function or an xsl:function
//! (xqeval::call_body), a function item (ctx::call_inline) — enters
//! ctx::Recursion, and the next level is refused err:XPDY0130 (XPath 3.1
//! §2.3.1's implementation limit, the CL engine's code for the same limit,
//! cl plan-0596): `recursion-stack' natively, under
//! ctx::RECURSION_STACK_RESERVE of the thread's stack left;
//! `recursion-depth' on wasm32, at xdm::host::PAGE_RECURSION, where the
//! engine's own stack cannot be read; or at the depth bound a host sets
//! (Host::recursion_bound). A dynamic error: xsl:try catches it, and the
//! evaluation after it answers.
#![cfg(feature = "xslt")]

use std::sync::Arc;
use xdm::arena::TreeArena;
use xdm::host::{with_host, Host, Moment, Now};
use xdm::rt::Item;
use xdm::{Document, XdmError};
use weft_xpath_ir::ctx::Dyn;
use weft_xpath_ir::xslt::transform::{run, strip, Invocation};
use weft_xpath_ir::xslt::{compile_text, Resources};

struct None_;
impl Resources for None_ {
    fn read(&self, _uri: &str) -> Option<Vec<u8>> {
        None
    }
}

const XSL: &str = "xmlns:xsl='http://www.w3.org/1999/XSL/Transform'";

/// xsltmark's dbtail.xsl as XT-Speedo carries it.
const DBTAIL: &str = r#"<xsl:stylesheet xmlns:xsl="http://www.w3.org/1999/XSL/Transform" version="1.0">
<xsl:output encoding="utf-8"/>
<xsl:template match="table">
  <document>
    <xsl:apply-templates select="row[1]"/>
  </document>
</xsl:template>
<xsl:template match="row">
  <row>
    <first>
      <xsl:value-of select="firstname"/>
    </first>
    <last>
      <xsl:value-of select="lastname"/>
    </last>
  </row>
  <xsl:apply-templates select="following-sibling::row[1]"/>
</xsl:template>
</xsl:stylesheet>"#;

fn table(n: usize) -> String {
    let mut s = String::with_capacity(n * 56 + 16);
    s.push_str("<table>");
    for i in 0..n {
        s.push_str(&format!("<row><firstname>F{i}</firstname><lastname>L</lastname></row>"));
    }
    s.push_str("</table>");
    s
}

fn nested(n: usize) -> String {
    format!("{}x{}", "<a>".repeat(n), "</a>".repeat(n))
}

/// The stack each cell's transform runs on, natively (a debug build's
/// template level is about 57 KB; a test's own thread has 2 MB): a
/// thread of the host's recursion strategy, as the kernel's parser has;
/// on wasm32 the caller's stack.
const STACK: usize = 64 << 20;

/// XSLT over SOURCE (none: xsl:initial-template), its result serialized,
/// on a [`STACK`] of its own.
fn transform(xslt: &str, source: Option<&str>) -> Result<String, XdmError> {
    let (xslt, source) = (xslt.to_string(), source.map(str::to_string));
    // an XdmError is not Send: its code and message cross the thread
    let r = xdm::host::deep("", STACK, move |_| transform_here(&xslt, source.as_deref()).map_err(|e| (e.code.to_string(), e.message.to_string())));
    match r {
        Ok(r) => r.map_err(|(code, message)| XdmError::new(&code, message)),
        Err(p) => std::panic::resume_unwind(p),
    }
}

fn transform_here(xslt: &str, source: Option<&str>) -> Result<String, XdmError> {
    let sheet = compile_text(xslt, "file:///cell.xsl", &None_)?;
    let arena = TreeArena::new();
    let mut d = Dyn::empty();
    d.arena = Some(&arena);
    let source = match source {
        Some(s) => {
            let doc: &Document = arena.alloc(Document::parse_at(s, "file:///cell.xml")?);
            Some(Item::Node(strip(&sheet, doc, &d).root_ref()))
        }
        None => None,
    };
    let out = run(&sheet, &d, Invocation { source, ..Invocation::default() })?;
    weft_xpath_ir::serfn::serialize_document_checked(out.tree.as_ref().expect("a tree"), &out.params)
}

/// The refusal this target makes: by the depth on wasm32, where the
/// engine's stack cannot be read; by the stack's headroom natively.
fn refused_by_name(r: Result<String, XdmError>, what: &str) {
    let e = r.expect_err(what);
    assert_eq!(e.code, "XPDY0130", "{what}: {}", e.message);
    let name = if cfg!(target_family = "wasm") { "recursion-depth:" } else { "recursion-stack:" };
    assert!(e.message.starts_with(name), "{what}: {}", e.message);
}

fn calltpl(n: usize) -> String {
    format!("<xsl:stylesheet {XSL} version='3.0'><xsl:template name='xsl:initial-template'><out><xsl:call-template name='down'><xsl:with-param name='n' select='{n}'/></xsl:call-template></out></xsl:template><xsl:template name='down'><xsl:param name='n'/><xsl:if test='$n gt 0'><d/><xsl:call-template name='down'><xsl:with-param name='n' select='$n - 1'/></xsl:call-template></xsl:if></xsl:template></xsl:stylesheet>")
}

fn function(n: usize) -> String {
    format!("<xsl:stylesheet {XSL} xmlns:f='urn:f' xmlns:xs='http://www.w3.org/2001/XMLSchema' exclude-result-prefixes='f xs' version='3.0'><xsl:function name='f:down' as='xs:integer'><xsl:param name='n' as='xs:integer'/><xsl:sequence select='if ($n le 0) then 0 else f:down($n - 1) + 1'/></xsl:function><xsl:template name='xsl:initial-template'><out><xsl:value-of select='f:down({n})'/></out></xsl:template></xsl:stylesheet>")
}

fn inline(n: usize) -> String {
    format!("<xsl:stylesheet {XSL} version='3.0'><xsl:template name='xsl:initial-template'><out><xsl:value-of select='let $f := function($f, $n) {{ if ($n le 0) then 0 else $f($f, $n - 1) + 1 }} return $f($f, {n})'/></out></xsl:template></xsl:stylesheet>")
}

#[test]
fn dbtail_at_10000_rows_is_refused_by_name() {
    refused_by_name(transform(DBTAIL, Some(&table(10_000))), "dbtail at 10,000");
}

#[test]
fn dbtail_at_100000_rows_is_refused_by_name() {
    refused_by_name(transform(DBTAIL, Some(&table(100_000))), "dbtail at 100,000");
}

#[test]
fn every_door_refuses_a_recursion_without_end() {
    refused_by_name(transform(&calltpl(100_000), None), "xsl:call-template");
    refused_by_name(transform(&function(100_000), None), "xsl:function");
    refused_by_name(transform(&inline(100_000), None), "an inline function item");
    refused_by_name(transform(&format!("<xsl:stylesheet {XSL} version='1.0'/>"), Some(&nested(100_000))), "the built-in rule");
}

#[test]
fn xsl_try_catches_the_refusal() {
    let x = format!("<xsl:stylesheet {XSL} xmlns:err='http://www.w3.org/2005/xqt-errors' exclude-result-prefixes='err' version='3.0'><xsl:template match='/'><out><xsl:try><xsl:apply-templates select='table/row[1]'/><xsl:catch><caught code='{{$err:code}}'/></xsl:catch></xsl:try></out></xsl:template><xsl:template match='row'><r/><xsl:apply-templates select='following-sibling::row[1]'/></xsl:template></xsl:stylesheet>");
    let got = transform(&x, Some(&table(100_000))).expect("caught");
    assert!(got.ends_with("<out><caught code=\"err:XPDY0130\"/></out>"), "{got}");
}

#[test]
fn the_evaluation_after_a_refusal_answers() {
    refused_by_name(transform(&inline(100_000), None), "an inline function item");
    let got = transform(&format!("<xsl:stylesheet {XSL} version='3.0'><xsl:template name='xsl:initial-template'><ok><xsl:value-of select='1 + 1'/></ok></xsl:template></xsl:stylesheet>"), None).expect("the next transform");
    assert!(got.ends_with("<ok>2</ok>"), "{got}");
}

#[test]
fn a_shallow_recursion_answers() {
    let got = transform(DBTAIL, Some(&table(100))).expect("dbtail at 100");
    assert!(got.ends_with("<row><first>F99</first><last>L</last></row></document>"), "{got}");
    assert!(transform(&calltpl(100), None).expect("call-template at 100").ends_with(&format!("{}</out>", "<d/>".repeat(100))));
    assert!(transform(&function(100), None).expect("xsl:function at 100").ends_with("<out>100</out>"));
    assert!(transform(&inline(100), None).expect("inline at 100").ends_with("<out>100</out>"));
}

/// The target's own host with a depth bound of its own.
struct Bounded(usize);

impl Host for Bounded {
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
        Some(self.0)
    }
}

#[test]
fn a_hosts_bound_is_the_depth() {
    // dbtail over N rows is N + 2 calls deep: the built-in rule at the
    // root, the table's template, a row's each
    let host = Arc::new(Bounded(50));
    let got = with_host(host.clone(), || transform(DBTAIL, Some(&table(48)))).expect("50 deep");
    assert!(got.ends_with("<row><first>F47</first><last>L</last></row></document>"), "{got}");
    let e = with_host(host, || transform(DBTAIL, Some(&table(49)))).expect_err("51 deep");
    assert_eq!(e.code, "XPDY0130");
    assert!(e.message.starts_with("recursion-depth: template rule 1 not applied: 50 calls deep, at the host's bound of 50"), "{}", e.message);
}
