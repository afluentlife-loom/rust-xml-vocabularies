//! cl plan-0725 (decision 1244): A HOST'S QUOTA OVER A TRANSFORMATION, held by
//! cells. Armed on `Dyn::meter' as plan-0445 has it, it was passed in four
//! ways: by a loop with no expression in it, which took no step; by
//! fn:transform, whose context had a meter and a depth of its own; by a static
//! expression, evaluated while the stylesheet is compiled
//! (`Resources::quota'); and by an xsl:try, after which a run whose limit was
//! reached ended as if it had succeeded.
#![cfg(feature = "xslt")]

use weft_xpath_ir::ctx::{Dyn, Quota};
use weft_xpath_ir::xslt::transform::{run, Invocation};
use weft_xpath_ir::xslt::{compile_text, Resources, XSL_NS};
use xdm::arena::TreeArena;

/// No modules; STEPS for the static expressions.
struct Steps(Option<u64>);
impl Resources for Steps {
    fn read(&self, _uri: &str) -> Option<Vec<u8>> {
        None
    }
    fn quota(&self) -> Quota {
        Quota { steps: self.0, ..Quota::default() }
    }
}

/// The text of the result of a stylesheet of BODY, held to STEPS as it runs
/// and to STATIC_STEPS as it is compiled, and the steps it took; or its
/// refusal's message, which is XPDY0130's.
fn take(body: &str, steps: Option<u64>, static_steps: Option<u64>) -> Result<(String, u64), String> {
    let sheet = format!("<xsl:stylesheet version='3.0' xmlns:xsl='{XSL_NS}' xmlns:f='f'><xsl:function name='f:down'><xsl:param name='n'/><xsl:sequence select='if ($n eq 0) then 0 else f:down($n - 1) + 1'/></xsl:function>{body}</xsl:stylesheet>");
    weft_xpath_ir::parse::on_stack(weft_xpath_ir::parse::STACK, || {
        let said = |e: xdm::XdmError| {
            assert_eq!(e.code, "XPDY0130", "{}", e.message);
            e.message
        };
        let sheet = compile_text(&sheet, "file:///s.xsl", &Steps(static_steps)).map_err(said)?;
        let arena = TreeArena::new();
        let mut d = Dyn::empty();
        d.arena = Some(&arena);
        d.meter.arm(Quota { steps, ..Quota::default() }).unwrap();
        let out = run(&sheet, &d, Invocation { template: Some(format!("Q{{{XSL_NS}}}initial-template")), ..Invocation::default() }).map_err(said)?;
        Ok((out.tree.unwrap().root_ref().string_value(), d.meter.steps()))
    })
    .expect("no panic")
}

fn initial(content: &str) -> String {
    format!("<xsl:template name='xsl:initial-template'>{content}</xsl:template>")
}

#[track_caller]
fn spent<T: std::fmt::Debug>(r: Result<T, String>) {
    let e = r.expect_err("the budget spent");
    assert!(e.starts_with("quota-steps: "), "{e}");
}

/// An inner stylesheet's f:down(N), by fn:transform.
fn inner(n: u32) -> String {
    format!("transform(map{{\"stylesheet-text\": \"&lt;xsl:stylesheet version=&apos;3.0&apos; xmlns:xsl=&apos;{XSL_NS}&apos; xmlns:f=&apos;f&apos;>&lt;xsl:function name=&apos;f:down&apos;>&lt;xsl:param name=&apos;n&apos;/>&lt;xsl:sequence select=&apos;if ($n eq 0) then 0 else f:down($n - 1) + 1&apos;/>&lt;/xsl:function>&lt;xsl:template name=&apos;xsl:initial-template&apos;>&lt;xsl:value-of select=&apos;f:down({n})&apos;/>&lt;/xsl:template>&lt;/xsl:stylesheet>\"}})?output")
}

#[test]
fn a_loop_with_no_expression_takes_steps() {
    for content in ["<xsl:for-each select='1 to 1000'><a/></xsl:for-each>", "<xsl:iterate select='1 to 1000'><a/></xsl:iterate>"] {
        spent(take(&initial(content), Some(200), None));
        assert!(take(&initial(content), Some(10_000), None).is_ok());
    }
    // and so does a call: 2 to the 20th of them, none over 21 deep
    let calls: String = (0..20).map(|i| format!("<xsl:template name='t{i}'><xsl:call-template name='t{}'/><xsl:call-template name='t{}'/></xsl:template>", i + 1, i + 1)).collect();
    spent(take(&format!("{calls}<xsl:template name='t20'/>{}", initial("<xsl:call-template name='t0'/>")), Some(1000), None));
}

#[test]
fn what_transform_runs_spends_the_caller_s() {
    let once = initial(&format!("<xsl:value-of select='{}'/>", inner(3)));
    let (text, one) = take(&once, Some(10_000), None).unwrap();
    assert_eq!(text, "3");
    // its steps are the caller's: more than the caller's own few
    let (_, none) = take(&initial("<xsl:value-of select='3'/>"), Some(10_000), None).unwrap();
    assert!(one > none + 10, "{one} {none}");
    // one is refused past what is left, and the last of several is, each of
    // which is within it
    spent(take(&initial(&format!("<xsl:value-of select='{}'/>", inner(60))), Some(200), None));
    // and so does what is evaluated while its stylesheet is compiled
    let compiled = |steps| take(&initial(&format!("<xsl:value-of select='{}'/>", inner(3).replace("&lt;xsl:template", "&lt;xsl:variable name=&apos;v&apos; static=&apos;yes&apos; select=&apos;count((1 to 150000)[. mod 7 = 1])&apos;/>&lt;xsl:template"))), Some(steps), None);
    assert_eq!(compiled(1_000_000).unwrap().0, "3");
    spent(compiled(10_000));
    let many = initial(&format!("<xsl:for-each select='1 to 20'><xsl:value-of select='{}'/></xsl:for-each>", inner(3)));
    spent(take(&many, Some(one * 5), None));
    assert_eq!(take(&many, Some(one * 40), None).unwrap().0, "3".repeat(20));
}

#[test]
fn a_static_expression_is_held_to_the_compilation_s() {
    let one = "<xsl:variable name='v' static='yes' select='count((1 to 150000)[. mod 7 = 1])'/>";
    let two = format!("{one}{}", one.replace("'v'", "'w'"));
    let x = initial("x");
    assert!(take(&format!("{two}{x}"), None, None).is_ok());
    spent(take(&format!("{one}{x}"), None, Some(1000)));
    spent(take(&format!("<xsl:variable name='v' select='1' use-when='count((1 to 150000)[. mod 7 = 1]) gt 0'/>{x}"), None, Some(1000)));
    // one budget for them all
    assert!(take(&format!("{one}{x}"), None, Some(1_000_000)).is_ok());
    let needs = (1..).map(|k| k * 50_000).find(|n| take(&format!("{one}{x}"), None, Some(*n)).is_ok()).unwrap();
    spent(take(&format!("{two}{x}"), None, Some(needs)));
}

#[test]
fn a_refusal_caught_is_the_run_s() {
    for catch in ["<xsl:catch>CAUGHT</xsl:catch>", "<xsl:catch/>"] {
        let body = |inside: &str| initial(&format!("<xsl:try><xsl:value-of select='{inside}'/>{catch}</xsl:try>"));
        spent(take(&body("f:down(60)"), Some(200), None));
        spent(take(&body(&inner(60)), Some(200), None));
        // another error is caught as it was
        assert!(take(&body("error()"), Some(200), None).is_ok());
    }
}
