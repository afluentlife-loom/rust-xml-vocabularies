//! XSLT 3.0 §19 Streamability in the run-time XSLT compiler (cl plan-0699,
//! decision 1199): the specification's own worked examples of posture and
//! sweep, and the guarantee — a construct declared streamable that is not
//! guaranteed-streamable is XTSE3430 (XSLT 3.0 §19.10), and one that is runs.
//! Until then route A had no such analysis and ran what must be refused.

use weft_xpath_ir::parse::{on_stack, peg::Mode, read_here, ReadOptions, STACK};
use weft_xpath_ir::xslt::streamability::{Ctx, Env, DOCUMENT, NODES};
use weft_xpath_ir::xslt::{compile_text, streamability_report, transform::transform_text, Resources};

/// Expression, posture, sweep, and whether the context item is a document
/// node (any node otherwise): XSLT 3.0's examples in its §19.3 to §19.8, as
/// the CL engine's test/stream-type-driver.lisp holds them.
const EXAMPLES: &[(&str, &str, &str, bool)] = &[
    ("name()", "grounded", "motionless", false),
    ("string(title)", "grounded", "consuming", false),
    ("parent::*", "climbing", "motionless", false),
    ("child::x/ancestor::y", "climbing", "consuming", false),
    ("@status", "striding", "motionless", false),
    ("child::*", "striding", "consuming", false),
    ("descendant::*", "crawling", "consuming", false),
    ("preceding::*", "roaming", "free-ranging", false),
    ("a/b/c", "striding", "consuming", false),
    ("a/descendant::c", "crawling", "consuming", false),
    ("../@status", "striding", "motionless", false),
    ("copy-of(.)//a/following-sibling::*", "grounded", "consuming", false),
    ("section//head", "crawling", "consuming", false),
    ("section//head[1]", "roaming", "free-ranging", false),
    ("a/@code", "striding", "consuming", false),
    ("a/descendant::b", "crawling", "consuming", false),
    ("./@code", "striding", "motionless", false),
    ("./a", "striding", "consuming", false),
    ("a/following::b", "roaming", "free-ranging", false),
    ("./.", "striding", "motionless", false),
    ("(@a, @b)", "striding", "motionless", false),
    ("count((.., *))", "roaming", "free-ranging", false),
    ("if ($x) then @name else name", "striding", "consuming", false),
    ("sum(remove(*, 1))", "grounded", "consuming", false),
    ("child::* instance of element(E)*", "grounded", "consuming", false),
    (". instance of element(E)*", "grounded", "motionless", false),
    (". | following-sibling::*", "roaming", "free-ranging", false),
    ("parent::A | */ancestor::B", "climbing", "consuming", false),
    ("* | */*", "crawling", "consuming", false),
    ("child::div | parent::div", "roaming", "free-ranging", false),
    ("count(descendant::chapter)", "grounded", "consuming", false),
    ("tail(descendant::chapter)", "crawling", "consuming", false),
    ("head(descendant::chapter)", "striding", "consuming", false),
    ("string-join(descendant::section)", "grounded", "consuming", false),
    ("(descendant::x)[3]", "striding", "consuming", false),
    ("data(.)", "grounded", "consuming", false),
    ("reverse(.)", "roaming", "free-ranging", false),
    ("base-uri()", "grounded", "motionless", false),
    ("key('k', 'v')", "roaming", "free-ranging", false),
    ("concat(., 'a', @b, name())", "grounded", "consuming", false),
    ("map:get($m, .)", "grounded", "consuming", false),
    ("array:size([1])", "grounded", "motionless", false),
    ("string-join(*, ',')", "grounded", "consuming", false),
    ("position()", "grounded", "motionless", false),
    ("last()", "roaming", "free-ranging", false),
    ("current-grouping-key()", "grounded", "motionless", false),
    ("outermost(descendant::x)", "striding", "consuming", false),
    ("innermost(descendant::x)", "roaming", "free-ranging", false),
    ("fold-right(*, 0, $f)", "roaming", "free-ranging", false),
    ("fold-left(*, 0, $f)", "roaming", "free-ranging", false),
    ("fold-left(/*/transaction, 0, function($x as xs:decimal, $y as xs:decimal) as xs:decimal {$x+$y})", "grounded", "consuming", true),
    ("for-each(/*/transaction, function($x as xs:decimal) as xs:decimal {abs($x)})", "grounded", "consuming", true),
    ("for-each(*, abs#1)", "grounded", "consuming", false),
    ("for-each(*, function($x) { $x })", "roaming", "free-ranging", false),
    ("for-each-pair(*, @*, function($a as element(), $b as xs:string) { $a })", "roaming", "free-ranging", false),
    ("for-each-pair(*, 1 to 3, function($a as xs:string, $b as xs:integer) { $a })", "grounded", "consuming", false),
    ("$f(*)", "roaming", "free-ranging", false),
    ("(function($x as xs:decimal){$x})(*)", "grounded", "consuming", false),
    ("$m(.)", "roaming", "free-ranging", false),
    ("concat(., ?)", "grounded", "consuming", false),
    ("abs(?)", "grounded", "motionless", false),
    ("abs#1", "grounded", "motionless", false),
    ("name#0", "roaming", "free-ranging", false),
    ("last#0", "roaming", "free-ranging", false),
    ("reverse(ancestor::*)/name()", "roaming", "free-ranging", false),
    ("reverse(ancestor::*/name())", "grounded", "motionless", false),
];

#[test]
fn the_specifications_examples() {
    let wrong = on_stack(STACK, || {
        let env = Env::default();
        let mut wrong = Vec::new();
        for (x, posture, sweep, document) in EXAMPLES {
            let mut cx = Ctx::new(&env);
            cx.kinds = if *document { DOCUMENT } else { NODES };
            let (sx, _) = read_here(x, ReadOptions { mode: Mode::XPath, xml11: false, v40: false, update: false }).expect("it parses");
            let v = cx.of(&sx);
            if (v.posture.name(), v.sweep.name()) != (*posture, *sweep) {
                wrong.push(format!("{x}: {} {}, not {posture} {sweep}", v.posture.name(), v.sweep.name()));
            }
        }
        wrong
    })
    .unwrap();
    assert_eq!(wrong, Vec::<String>::new());
}

struct Nothing;

impl Resources for Nothing {
    fn read(&self, _uri: &str) -> Option<Vec<u8>> {
        None
    }
}

fn sheet(declarations: &str) -> String {
    format!("<xsl:stylesheet version='3.0' xmlns:xsl='http://www.w3.org/1999/XSL/Transform' xmlns:xs='http://www.w3.org/2001/XMLSchema' xmlns:f='urn:f' exclude-result-prefixes='#all'>{declarations}</xsl:stylesheet>")
}

/// The code a stylesheet of DECLARATIONS is refused with, or none.
fn refused(declarations: &str) -> Option<String> {
    compile_text(&sheet(declarations), "file:///pins/s.xsl", &Nothing).err().map(|e| e.code)
}

/// A rule of a streamable mode, its body BODY.
fn rule(body: &str) -> String {
    format!("<xsl:mode streamable='yes'/><xsl:template match='a'>{body}</xsl:template>")
}

#[test]
fn a_rule_of_a_streamable_mode() {
    let holds = [
        "<b><xsl:value-of select='c/d'/></b>",
        "<xsl:apply-templates/>",
        "<xsl:copy><xsl:copy-of select='@*'/><xsl:apply-templates/></xsl:copy>",
        "<xsl:for-each select='c'><xsl:value-of select='@x, ../@y, .'/></xsl:for-each>",
        "<xsl:for-each-group select='c' group-adjacent='@k'><g><xsl:copy-of select='current-group()'/></g></xsl:for-each-group>",
        "<xsl:iterate select='c'><xsl:param name='n' as='xs:integer' select='0'/><xsl:on-completion select='$n'/><xsl:next-iteration><xsl:with-param name='n' select='$n + @v'/></xsl:next-iteration></xsl:iterate>",
        "<xsl:fork><xsl:sequence select='count(c)'/><xsl:sequence select='sum(d)'/></xsl:fork>",
        "<xsl:map><xsl:map-entry key=\"'c'\" select='count(c)'/><xsl:map-entry key=\"'d'\" select='count(d)'/></xsl:map>",
        "<xsl:variable name='v' as='xs:string' select='@x'/><xsl:value-of select='$v'/>",
        "<xsl:choose><xsl:when test='@x'><xsl:value-of select='c'/></xsl:when><xsl:otherwise><xsl:value-of select='d'/></xsl:otherwise></xsl:choose>",
        "<xsl:value-of select='copy-of(.)/(c, d)'/>",
    ];
    for b in holds {
        assert_eq!(refused(&rule(b)), None, "{b}");
    }
    let fails = [
        // two downward selections
        "<b><xsl:value-of select='c'/><xsl:value-of select='d'/></b>",
        "<xsl:value-of select='preceding-sibling::a'/>",
        "<xsl:value-of select='c[last()]'/>",
        // a streamed node returned, held, sorted, or grouped by its key
        "<xsl:sequence select='c'/>",
        "<xsl:variable name='v' select='c'/><xsl:value-of select='$v'/>",
        "<xsl:for-each select='c'><xsl:sort select='@x'/><xsl:value-of select='.'/></xsl:for-each>",
        "<xsl:for-each-group select='c' group-by='@k'><xsl:value-of select='current-grouping-key()'/></xsl:for-each-group>",
        // a crawling population whose body consumes
        "<xsl:for-each select='descendant::c'><xsl:value-of select='.'/></xsl:for-each>",
        "<xsl:apply-templates select='c' mode='other'/>",
        "<xsl:number/>",
        // XSLT 1.0 behaviour (XSLT 3.0 §3.9)
        "<b xsl:version='1.0'><xsl:value-of select='c'/></b>",
    ];
    for b in fails {
        assert_eq!(refused(&rule(b)).as_deref(), Some("XTSE3430"), "{b}");
        // the same rule in a mode that is not declared streamable compiles
        assert_eq!(refused(&rule(b).replace("streamable='yes'", "streamable='no'")), None, "{b}");
    }
}

#[test]
fn a_pattern_is_motionless() {
    for (m, holds) in [("a[@x = 1]", true), ("a[b]", false), ("a[1]", false), ("a[position() = last()]", false), ("a/b[ancestor::c]", true), ("text()[. = 'x']", true), ("a | b[@x]", true), ("key('k', 'v')", false)] {
        let r = refused(&format!("<xsl:mode streamable='yes'/><xsl:key name='k' match='a' use='@x'/><xsl:template match=\"{m}\"/>"));
        assert_eq!(r.as_deref(), if holds { None } else { Some("XTSE3430") }, "{m}");
    }
}

#[test]
fn the_other_declarations() {
    let function = |category: &str, t: &str, body: &str| format!("<xsl:function name='f:f' streamability='{category}'><xsl:param name='n' as='{t}'/>{body}</xsl:function>");
    let cells = [
        (function("absorbing", "element()*", "<xsl:sequence select='count($n)'/>"), None),
        (function("inspection", "element()", "<xsl:sequence select='name($n)'/>"), None),
        (function("inspection", "element()*", "<xsl:sequence select='count($n)'/>"), Some("XTSE3430")),
        (function("inspection", "element()", "<xsl:sequence select='string($n)'/>"), Some("XTSE3430")),
        (function("shallow-descent", "element()", "<xsl:sequence select='$n/a'/>"), None),
        (function("deep-descent", "element()", "<xsl:sequence select='$n//a'/>"), None),
        (function("ascent", "element()", "<xsl:sequence select='$n/ancestor::a'/>"), None),
        (function("filter", "element()", "<xsl:sequence select='$n[@x]'/>"), None),
        (function("filter", "element()", "<xsl:sequence select='$n[a]'/>"), Some("XTSE3430")),
        ("<xsl:function name='f:f' streamability='absorbing'>1</xsl:function>".to_string(), Some("XTSE3155")),
        ("<xsl:attribute-set name='s' streamable='yes'><xsl:attribute name='x' select='@y'/></xsl:attribute-set>".to_string(), None),
        ("<xsl:attribute-set name='s' streamable='yes'><xsl:attribute name='x' select='y'/></xsl:attribute-set>".to_string(), Some("XTSE3430")),
        ("<xsl:attribute-set name='t'/><xsl:attribute-set name='s' streamable='yes' use-attribute-sets='t'/>".to_string(), Some("XTSE0730")),
        ("<xsl:accumulator name='c' streamable='yes' as='xs:integer' initial-value='0'><xsl:accumulator-rule match='a' select='$value + 1'/></xsl:accumulator>".to_string(), None),
        ("<xsl:accumulator name='c' streamable='yes' initial-value='0'><xsl:accumulator-rule match='a' select='$value + count(b)'/></xsl:accumulator>".to_string(), Some("XTSE3430")),
        ("<xsl:template name='t'><xsl:source-document streamable='yes' href='x'><xsl:value-of select='a/b'/></xsl:source-document></xsl:template>".to_string(), None),
        ("<xsl:template name='t'><xsl:source-document streamable='yes' href='x'><xsl:sequence select='a/b'/></xsl:source-document></xsl:template>".to_string(), Some("XTSE3430")),
        ("<xsl:variable name='v'><xsl:source-document streamable='yes' href='x'><xsl:sequence select='a/b'/></xsl:source-document></xsl:variable>".to_string(), Some("XTSE3430")),
        ("<xsl:mode streamable='yes'/><xsl:mode streamable='no'/>".to_string(), Some("XTSE0545")),
    ];
    for (d, code) in cells {
        assert_eq!(refused(&d).as_deref(), code, "{d}");
    }
}

#[test]
fn what_is_guaranteed_runs() {
    let s = sheet("<xsl:output omit-xml-declaration='yes'/><xsl:mode streamable='yes' on-no-match='shallow-copy'/><xsl:template match='b'><c n='{@n}'><xsl:value-of select='d'/></c></xsl:template>");
    assert_eq!(transform_text(&s, Some("<a><b n='1'><d>x</d></b><b n='2'><d>y</d></b></a>"), None).as_deref(), Ok("<a><c n=\"1\">x</c><c n=\"2\">y</c></a>"));
}

#[test]
fn each_rule_has_its_own_verdict() {
    let s = sheet("<xsl:template match='a | @b'><xsl:apply-templates select='@*, node()'/></xsl:template><xsl:template match='c'><xsl:value-of select='d'/><xsl:value-of select='e'/></xsl:template>");
    let rows = streamability_report(&s, "file:///pins/s.xsl", &Nothing).unwrap();
    // nothing is declared streamable: its four kinds of other declaration
    // hold, and the rules are judged as if the modes were
    assert_eq!(rows.iter().filter(|r| r.declared).count(), 4);
    let got: Vec<(&str, bool)> = rows.iter().filter(|r| !r.declared).map(|r| (r.pattern.as_deref().unwrap_or(""), r.refusal.is_none())).collect();
    // an element's attributes and children in one sequence are two streamed
    // operands (XSLT 3.0 §19.8.1); an attribute has neither
    assert_eq!(got, [("a | @b", false), ("a | @b", true), ("c", false)]);
}
