//! External entities through the host's loader (cl plan-0699): a host that
//! loads modules and documents by URI — a page, which has no file system —
//! answers for the external entities and DTD subsets they name too, by their
//! absolute URIs; a host that does not say so refuses them as before (cl
//! plan-0442).

use std::collections::HashMap;
use std::sync::Mutex;
use weft_xpath_ir::ctx::{DocSource, Dyn};
use weft_xpath_ir::xslt::transform::{run, Invocation};
use weft_xpath_ir::xslt::{compile_text, Resources};
use xdm::arena::TreeArena;

/// What a page's server has, and what was asked of it.
struct Server {
    has: HashMap<&'static str, &'static str>,
    entities: bool,
    asked: Mutex<Vec<String>>,
}

impl Server {
    fn entity(&self, uri: &str) -> Option<Vec<u8>> {
        if !self.entities {
            return None;
        }
        self.asked.lock().unwrap().push(uri.to_string());
        self.has.get(uri).map(|t| t.as_bytes().to_vec())
    }
}

impl Resources for Server {
    fn read(&self, uri: &str) -> Option<Vec<u8>> {
        self.has.get(uri).map(|t| t.as_bytes().to_vec())
    }
    fn entity(&self, uri: &str) -> Option<Vec<u8>> {
        Server::entity(self, uri)
    }
}

impl DocSource for Server {
    fn path_of(&self, uri: &str) -> Option<String> {
        Some(uri.to_string())
    }
    fn bytes(&self, path: &str) -> Option<&[u8]> {
        self.has.get(path).map(|t| t.as_bytes())
    }
    fn entity(&self, uri: &str) -> Option<Vec<u8>> {
        Server::entity(self, uri)
    }
}

const MAIN: &str = "<!DOCTYPE xsl:stylesheet [<!ENTITY % names SYSTEM 'common/names.ent'>%names;<!ENTITY body SYSTEM 'common/body.xml'>]>
<xsl:stylesheet version='3.0' xmlns:xsl='http://www.w3.org/1999/XSL/Transform'><xsl:output omit-xml-declaration='yes'/><xsl:import href='common/m.xsl'/>
<xsl:template name='xsl:initial-template'><o n='&name;'>&body;<xsl:call-template name='m'/></o></xsl:template></xsl:stylesheet>";

fn server(entities: bool, streamable: bool) -> Server {
    let has = HashMap::from([
        ("https://h/s/common/names.ent", "<?xml encoding='UTF-8'?><!ENTITY name 'N'><!ENTITY % more SYSTEM '../more.ent'>%more;"),
        ("https://h/s/more.ent", "<!ENTITY deep 'D'>"),
        ("https://h/s/common/body.xml", "<b>&deep;</b>"),
        ("https://h/s/common/m.xsl", if streamable {
            "<xsl:stylesheet version='3.0' xmlns:xsl='http://www.w3.org/1999/XSL/Transform'><xsl:template name='m'><xsl:source-document streamable='yes' href='https://h/d.xml'><xsl:value-of select='d/e'/></xsl:source-document></xsl:template></xsl:stylesheet>"
        } else {
            "<xsl:stylesheet version='3.0' xmlns:xsl='http://www.w3.org/1999/XSL/Transform'><xsl:template name='m'><xsl:value-of select=\"doc('https://h/d.xml')/d/e\"/></xsl:template></xsl:stylesheet>"
        }),
        ("https://h/d.xml", "<!DOCTYPE d SYSTEM 'd.dtd'><d>&e;</d>"),
        ("https://h/d.dtd", "<!ENTITY e SYSTEM 'e.xml'>"),
        ("https://h/e.xml", "<e>E</e>"),
    ]);
    Server { has, entities, asked: Mutex::default() }
}

fn answer(s: &'static Server) -> Result<String, String> {
    let sheet = compile_text(MAIN, "https://h/s/main.xsl", s).map_err(|e| e.code)?;
    let arena = TreeArena::new();
    let mut d = Dyn::empty();
    d.arena = Some(&arena);
    d.docs = Some(s);
    let o = run(&sheet, &d, Invocation::default()).map_err(|e| e.code)?;
    weft_xpath_ir::serfn::serialize_document_checked(&o.tree.expect("a tree"), &o.params).map_err(|e| e.code)
}

#[test]
fn a_modules_and_a_documents_entities() {
    for streamable in [false, true] {
        let s: &'static Server = Box::leak(Box::new(server(true, streamable)));
        assert_eq!(answer(s).as_deref(), Ok("<o n=\"N\"><b>D</b>E</o>"));
        let mut asked = s.asked.lock().unwrap().clone();
        asked.sort();
        asked.dedup();
        assert_eq!(asked, ["https://h/d.dtd", "https://h/e.xml", "https://h/s/common/body.xml", "https://h/s/common/names.ent", "https://h/s/more.ent"]);
    }
}

#[test]
fn a_host_that_grants_none_refuses_them() {
    let s: &'static Server = Box::leak(Box::new(server(false, false)));
    assert!(answer(s).is_err());
    assert!(s.asked.lock().unwrap().is_empty());
}

#[test]
fn what_the_loader_has_not() {
    use xdm::{dtd::with_loader, Document};
    let none = |_: &str| None;
    let bound = |d: &str, base: &str| with_loader(&none, || Document::parse_at(d, base).map(|d| d.root_ref().string_value()).map_err(|e| e.code));
    // a file no host supplied is refused by name, a place that is not local
    // was never one to open, and HTML's DTD is the kernel's table
    let plain = |d: &str, base: &str| Document::parse_at(d, base).map(|d| d.root_ref().string_value()).map_err(|e| e.code);
    for (d, base) in [
        ("<!DOCTYPE a [<!ENTITY e SYSTEM 'e.xml'>]><a>&e;</a>", "file:///nowhere/d.xml"),
        ("<!DOCTYPE a [<!ENTITY e SYSTEM 'e.xml'>]><a>x</a>", "file:///nowhere/d.xml"),
        ("<!DOCTYPE a SYSTEM 'a.dtd'><a>x</a>", "/nowhere/d.xml"),
        ("<!DOCTYPE a SYSTEM 'https://h/a.dtd'><a>x</a>", "file:///nowhere/d.xml"),
        ("<!DOCTYPE html PUBLIC '-//W3C//DTD XHTML 1.0 Strict//EN' 'http://www.w3.org/TR/xhtml1/DTD/xhtml1-strict.dtd'><html>&eacute;</html>", "file:///nowhere/d.xml"),
    ] {
        assert_eq!(bound(d, base), plain(d, base), "{d} at {base}");
    }
    // and nothing is left in force
    assert_eq!(plain("<!DOCTYPE a SYSTEM 'a.dtd'><a>x</a>", "file:///nowhere/d.xml").unwrap_err(), "FODC0016");
}
