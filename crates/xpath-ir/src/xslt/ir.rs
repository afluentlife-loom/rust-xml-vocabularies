//! A compiled stylesheet: its declarations and its sequence constructors
//! as instruction trees whose expressions are the plan's. Plain data, so a
//! compiled stylesheet is `Send + Sync` and outlives every document it is
//! run over, as a [`crate::plan::Plan`] does.

use crate::plan::Expr;
use crate::types::SeqType;
use std::collections::HashMap;
use std::sync::Arc;
use xdm::rt::OnNoMatch;

use super::pattern::{kind_slot, Filing, Pattern};
use xdm::rt::Item;
use xdm::NodeKind;

/// An attribute value template (XSLT 3.0 §5.6.1), or a text value
/// template (§5.6.2): fixed parts and expressions, in order.
#[derive(Debug, Clone)]
pub enum AvtPart {
    Lit(String),
    Expr(Expr),
    /// An expression under XSLT 1.0 behaviour: its first item only.
    First(Expr),
}

#[derive(Debug, Clone, Default)]
pub struct Avt(pub Vec<AvtPart>);

impl Avt {
    pub fn fixed(s: &str) -> Avt {
        Avt(vec![AvtPart::Lit(s.to_string())])
    }

    /// The text when it has no expression in it.
    pub fn as_fixed(&self) -> Option<String> {
        let mut out = String::new();
        for p in &self.0 {
            match p {
                AvtPart::Lit(s) => out.push_str(s),
                AvtPart::Expr(_) | AvtPart::First(_) => return None,
            }
        }
        Some(out)
    }
}

/// A variable's or parameter's value as written (§9.3): a select, a
/// sequence constructor, or neither.
#[derive(Debug)]
pub enum Value {
    Select(Expr),
    /// The constructor, and the base URI a temporary tree it builds has.
    Content(Vec<Instr>, Option<String>),
    Empty,
}

/// A sort key (§13.1).
#[derive(Debug)]
pub struct Sort {
    pub select: Option<Expr>,
    pub body: Vec<Instr>,
    pub order: Avt,
    pub data_type: Option<Avt>,
    pub case_order: Option<Avt>,
    pub lang: Option<Avt>,
    pub collation: Option<Avt>,
    pub stable: Option<Avt>,
    /// XSLT 1.0 behaviour: a key of several items takes its first.
    pub compat: bool,
    /// An [xsl:]default-collation is in scope (§3.7.1): the browser
    /// profile's collation does not replace it (cl plan-0628).
    pub default_collation: bool,
    /// The default collation in force on the element (§3.7.1), the first
    /// URI of its [xsl:]default-collation this kernel recognises, when it is
    /// not the codepoint collation: a sort with no collation, lang or
    /// case-order orders strings by it (§13.1.3 leaves the choice to the
    /// implementation; the CL engine's; cl plan-0666).
    pub in_force: Option<String>,
}

/// xsl:with-param.
#[derive(Debug)]
pub struct WithParam {
    pub name: String,
    pub value: Value,
    pub ty: Option<SeqType>,
    pub tunnel: bool,
}

/// A mode as an instruction names it.
#[derive(Debug, Clone, Copy)]
pub enum ModeRef {
    Named(usize),
    Current,
}

#[derive(Debug)]
pub enum GroupBy {
    By(Expr),
    Adjacent(Expr),
    StartingWith(Arc<Pattern>),
    EndingWith(Arc<Pattern>),
}

/// xsl:number's attributes (§12).
#[derive(Debug)]
pub struct Number {
    pub value: Option<Expr>,
    pub select: Option<Expr>,
    pub level: String,
    pub count: Option<Arc<Pattern>>,
    pub from: Option<Arc<Pattern>>,
    pub format: Avt,
    pub lang: Option<Avt>,
    pub letter_value: Option<Avt>,
    pub ordinal: Option<Avt>,
    pub grouping_separator: Option<Avt>,
    pub grouping_size: Option<Avt>,
    pub start_at: Option<Avt>,
    pub compat: bool,
}

/// The in-scope namespaces of the instruction, for a name computed at run
/// time (xsl:element, xsl:attribute): prefix → URI, "" the default.
pub type Namespaces = Arc<Vec<(String, String)>>;

#[derive(Debug)]
pub enum Instr {
    /// Literal text, or xsl:text.
    Text(String),
    /// A text value template (expand-text): its parts' values atomized and
    /// joined, one text node.
    Tvt(Avt),
    ValueOf { select: Option<Expr>, body: Vec<Instr>, separator: Option<Avt>, compat: bool },
    /// xsl:text or xsl:value-of with disable-output-escaping="yes" (XSLT
    /// 3.0 §26.2; cl plan-0628): the one inner instruction, its text
    /// marked — the engine's IR head disable-escaping.
    DisableEscaping(Box<Instr>),
    /// xsl:sequence's select, or an XPath value placed as content.
    Sequence(Expr),
    Literal(Box<LiteralElement>),
    Element { name: Avt, namespace: Option<Avt>, ns: Namespaces, sets: Vec<String>, body: Vec<Instr>, inherit: bool },
    Attribute { name: Avt, namespace: Option<Avt>, ns: Namespaces, select: Option<Expr>, separator: Option<Avt>, body: Vec<Instr> },
    Comment { select: Option<Expr>, body: Vec<Instr> },
    Pi { name: Avt, select: Option<Expr>, body: Vec<Instr> },
    Namespace { name: Avt, select: Option<Expr>, body: Vec<Instr> },
    Document { body: Vec<Instr>, base: Option<String> },
    Copy { select: Option<Expr>, body: Vec<Instr>, copy_namespaces: CopyNs, sets: Vec<String> },
    CopyOf { select: Expr, copy_namespaces: bool },
    If(Expr, Vec<Instr>),
    Choose(Vec<(Expr, Vec<Instr>)>, Option<Vec<Instr>>),
    ForEach { select: Expr, sorts: Vec<Sort>, body: Vec<Instr> },
    ForEachGroup { select: Expr, by: GroupBy, composite: bool, collation: Option<Avt>, sorts: Vec<Sort>, body: Vec<Instr> },
    /// A local variable: its value, its declared type, and what is in its
    /// scope (the constructor's following siblings).
    Let { value: Value, ty: Option<SeqType>, body: Vec<Instr> },
    ApplyTemplates { select: Option<Expr>, mode: ModeRef, params: Vec<WithParam>, sorts: Vec<Sort> },
    CallTemplate { template: usize, params: Vec<WithParam> },
    ApplyImports { params: Vec<WithParam> },
    NextMatch { params: Vec<WithParam> },
    Number(Box<Number>),
    Message { select: Option<Expr>, body: Vec<Instr>, terminate: Avt, code: ErrorCode },
    ResultDocument { href: Option<Avt>, format: Option<Avt>, attrs: Vec<(String, Avt)>, maps: Vec<String>, ns: Namespaces, body: Vec<Instr> },
    AnalyzeString { select: Expr, regex: Avt, flags: Avt, matching: Vec<Instr>, non_matching: Vec<Instr> },
    /// xsl:try: its body (select or constructor), its catch clauses (name
    /// tests, body: the $err:* variables are its first seven locals).
    Try { body: Vec<Instr>, catches: Vec<Catch> },
    /// xsl:iterate: the input, the parameters (locals, in order), the body,
    /// xsl:on-completion.
    Iterate { select: Expr, params: Vec<(Value, Option<SeqType>)>, names: Vec<String>, body: Vec<Instr>, completion: Vec<Instr> },
    NextIteration { params: Vec<WithParam> },
    Break { select: Option<Expr>, body: Vec<Instr> },
    /// xsl:where-populated (§8.4.1).
    WherePopulated(Vec<Instr>),
    /// A constructor holding xsl:on-empty / xsl:on-non-empty (§8.4.4): each
    /// instruction with its class (0 ordinary, 1 on-non-empty, 2 on-empty).
    Conditional(Vec<(u8, Instr)>),
    Map(Vec<Instr>),
    MapEntry { key: Expr, select: Option<Expr>, body: Vec<Instr> },
    PerformSort { select: Option<Expr>, sorts: Vec<Sort>, body: Vec<Instr> },
    SourceDocument { href: Avt, body: Vec<Instr>, base: String, streamable: bool },
    Assert { test: Expr, select: Option<Expr>, body: Vec<Instr>, code: ErrorCode },
    Evaluate(Box<Evaluate>),
    Merge(Box<Merge>),
    /// A sequence of instructions as one (xsl:fork's, a fallback's).
    Block(Vec<Instr>),
    /// An error raised only if the instruction is evaluated (§3.10:
    /// an unknown instruction with no fallback, in forwards-compatible
    /// mode; a not-yet): its code and message.
    Fail(String, String),
}

/// An xsl:catch: its name tests (namespace, local; None any), its body.
pub type Catch = (Vec<(Option<String>, Option<String>)>, Vec<Instr>);

/// xsl:accumulator (§18.2): its initial value and its rules, in the order
/// the kernel's walk fires them (the last matching one wins: ascending
/// precedence, priority, declaration order).
#[derive(Debug)]
pub struct Accumulator {
    pub name: String,
    pub initial: Expr,
    pub ty: Option<SeqType>,
    pub rules: Vec<AccumulatorRule>,
}

#[derive(Debug)]
pub struct AccumulatorRule {
    pub pattern: Arc<Pattern>,
    pub end: bool,
    /// Its new value, with $value (the accumulator's value) its local 0.
    pub value: Value,
}

/// xsl:merge (§15): its sources and its action.
#[derive(Debug)]
pub struct Merge {
    pub sources: Vec<MergeSource>,
    pub action: Vec<Instr>,
}

#[derive(Debug)]
pub struct MergeSource {
    pub name: Option<String>,
    pub for_each_item: Option<Expr>,
    pub for_each_source: Option<Expr>,
    pub select: Expr,
    pub sort_before: bool,
    pub keys: Vec<Sort>,
}

/// xsl:evaluate (§10.4): the expression's text is compiled when the
/// instruction runs, in the static context its attributes give.
#[derive(Debug)]
pub struct Evaluate {
    pub xpath: Expr,
    pub context_item: Option<Expr>,
    pub with_params: Vec<WithParam>,
    pub namespaces: Namespaces,
    pub base: Option<String>,
    pub as_type: Option<SeqType>,
    pub globals: Vec<String>,
    /// Its xsl:fallback children, run when dynamic evaluation is disabled.
    pub fallback: Option<Vec<Instr>>,
}

/// An expanded name with its prefix, as plain data (the kernel's QName
/// shares its strings by Rc, and a compiled stylesheet crosses threads).
#[derive(Debug, Clone)]
pub struct Name {
    pub uri: Option<String>,
    pub prefix: Option<String>,
    pub local: String,
}

impl Name {
    pub fn of(q: &xdm::tree::QName) -> Name {
        Name { uri: q.namespace.as_deref().map(str::to_string), prefix: q.prefix.as_deref().map(str::to_string), local: q.local.to_string() }
    }

    pub fn qname(&self) -> xdm::tree::QName {
        xdm::tree::QName::new(self.uri.as_deref(), self.prefix.as_deref(), &self.local)
    }
}

/// xsl:copy's copy-namespaces and inherit-namespaces (XSLT 3.0 §11.9.1).
#[derive(Debug, Clone, Copy)]
pub struct CopyNs {
    pub copied: bool,
    pub inherit: bool,
}

/// A literal result element (§11.1): its name, the namespace nodes it
/// copies from the stylesheet, its attributes, the attribute sets it uses.
#[derive(Debug)]
pub struct LiteralElement {
    pub name: Name,
    pub namespaces: Vec<(String, String)>,
    pub attrs: Vec<(Name, Avt)>,
    pub sets: Vec<String>,
    pub body: Vec<Instr>,
    pub inherit: bool,
}

#[derive(Debug)]
pub struct Param {
    pub name: String,
    pub ty: Option<SeqType>,
    pub value: Value,
    pub required: bool,
    pub tunnel: bool,
}

/// An xsl:message's or xsl:assert's error-code attribute and the namespaces
/// in scope on the instruction, which its EQName is resolved in (cl
/// plan-0666; boxed, so an instruction is no larger for it).
pub type ErrorCode = Option<Box<(Avt, Vec<(String, String)>)>>;

#[derive(Debug)]
pub struct Template {
    /// Its name as the plan writes names (`local' or `Q{uri}local').
    pub name: Option<String>,
    pub params: Vec<Param>,
    pub body: Vec<Instr>,
    pub ty: Option<SeqType>,
    pub precedence: usize,
    /// Its xsl:context-item says use="required" (XSLT 3.0 §10.1.1): invoked
    /// with the context item absent it raises XTTE3090 (cl plan-0666).
    pub context_required: bool,
}

/// One template rule of a mode: one alternative of a template's pattern.
#[derive(Debug)]
pub struct Rule {
    pub pattern: Arc<Pattern>,
    pub priority: f64,
    pub precedence: usize,
    pub order: usize,
    pub template: usize,
}

#[derive(Debug)]
pub struct Mode {
    pub name: String,
    /// In conflict-resolution order: precedence, then priority, then the
    /// last declared first.
    pub rules: Vec<Rule>,
    /// RULES filed by what each can match (cl plan-0645).
    pub index: RuleIndex,
    pub on_no_match: OnNoMatch,
    pub fail_on_multiple: bool,
    /// Declared streamable="yes", and so guaranteed (cl plan-0699).
    pub streamable: bool,
}

/// A mode's template rules filed by what each alternative can match (cl
/// plan-0645, decision 1087; the functional description's section 9): an
/// element's or an attribute's local name or a processing instruction's
/// target, a node kind, or any item. Each
/// list holds positions in Mode::rules, ascending, so a node's candidates —
/// its name's list, its kind's and the any list, merged — come in XSLT 3.0
/// §6.4's conflict-resolution order, precedence, priority and declaration
/// order ranked once at compile time; the first that matches is the rule.
/// A filing is a superset (super::pattern::Filing): a rule filed
/// elsewhere cannot match the node, and is never tried.
///
/// The technique: spec:doc-rust-template-rules#rule-index (implements) “Rules are filed by what they can match”.
#[derive(Debug, Default)]
pub struct RuleIndex {
    pub elements: HashMap<String, Vec<u32>>,
    pub attributes: HashMap<String, Vec<u32>>,
    pub pis: HashMap<String, Vec<u32>>,
    /// By node kind, in super::pattern::kind_slot's order.
    pub kinds: [Vec<u32>; 7],
    pub any: Vec<u32>,
}

impl RuleIndex {
    pub fn of(rules: &[Rule]) -> RuleIndex {
        let mut ix = RuleIndex::default();
        for (i, r) in rules.iter().enumerate() {
            let i = i as u32;
            match r.pattern.filing() {
                Filing::Any => ix.any.push(i),
                Filing::Element(l) => ix.elements.entry(l).or_default().push(i),
                Filing::Attribute(l) => ix.attributes.entry(l).or_default().push(i),
                Filing::Pi(t) => ix.pis.entry(t).or_default().push(i),
                Filing::Kinds(bits) => {
                    for (k, list) in ix.kinds.iter_mut().enumerate() {
                        if bits & (1 << k) != 0 {
                            list.push(i);
                        }
                    }
                }
            }
        }
        ix
    }

    /// The three lists ITEM's candidates are merged from: its name's, its
    /// kind's and the any list (a non-node's the any list alone).
    pub fn lists<'a>(&'a self, item: &Item<'_>) -> [&'a [u32]; 3] {
        match item {
            Item::Node(n) => {
                let kind = n.kind();
                let by_name = match kind {
                    NodeKind::Element => n.name().and_then(|q| self.elements.get(q.local.as_ref())),
                    NodeKind::Attribute => n.name().and_then(|q| self.attributes.get(q.local.as_ref())),
                    NodeKind::ProcessingInstruction => n.name().and_then(|q| self.pis.get(q.local.as_ref())),
                    _ => None,
                };
                [by_name.map_or(&[][..], Vec::as_slice), &self.kinds[kind_slot(kind)], &self.any]
            }
            _ => [&[], &[], &self.any],
        }
    }
}

/// The positions of LISTS merged, ascending, from START: a node's
/// candidate rules in conflict-resolution order.
pub struct Candidates<'a> {
    lists: [&'a [u32]; 3],
    at: [usize; 3],
}

impl<'a> Candidates<'a> {
    pub fn new(lists: [&'a [u32]; 3], start: usize) -> Candidates<'a> {
        let at = lists.map(|l| l.partition_point(|&i| (i as usize) < start));
        Candidates { lists, at }
    }
}

impl Iterator for Candidates<'_> {
    type Item = usize;
    fn next(&mut self) -> Option<usize> {
        let mut best: Option<(u32, usize)> = None;
        for k in 0..3 {
            if let Some(&i) = self.lists[k].get(self.at[k]) {
                if best.is_none_or(|(b, _)| i < b) {
                    best = Some((i, k));
                }
            }
        }
        let (i, k) = best?;
        self.at[k] += 1;
        Some(i as usize)
    }
}

#[derive(Debug)]
pub struct Global {
    pub name: String,
    /// Its value as the plan evaluates it, its declared type's conversion
    /// included.
    pub expr: Expr,
    pub ty: Option<SeqType>,
    pub param: bool,
    pub required: bool,
}

#[derive(Debug)]
pub struct Key {
    pub name: String,
    pub pattern: Arc<Pattern>,
    pub value: Value,
    pub composite: bool,
}

pub struct Stylesheet {
    pub templates: Vec<Template>,
    pub named: HashMap<String, usize>,
    pub modes: Vec<Mode>,
    pub default_mode: usize,
    pub functions: Arc<Vec<crate::xqeval::UserFn>>,
    pub globals: Vec<Global>,
    pub keys: Vec<Key>,
    pub output: crate::serfn::Params,
    pub outputs: HashMap<String, crate::serfn::Params>,
    pub character_maps: HashMap<String, Vec<(char, String)>>,
    pub strip: Vec<xdm::rt::StripRule>,
    pub decimal_formats: Vec<(Option<String>, crate::fmtnum::DecimalFormat)>,
    pub attribute_sets: HashMap<String, Vec<(Vec<String>, Vec<Instr>)>>,
    pub base: String,
    /// The stylesheet's own namespaces at its root element (fn:QName casts
    /// read the dynamic context's).
    pub namespaces: Vec<(String, String)>,
    pub default_collation: Option<String>,
    /// The URIs of the stylesheet's modules.
    pub modules: Vec<String>,
    /// Did the unnamed xsl:output declare a method?
    pub method_declared: bool,
    pub accumulators: Vec<Accumulator>,
    /// A mode, an xsl:source-document or an xsl:merge-source is declared
    /// streamable (cl plan-0699): a host that can write a result as it is made
    /// has reason to.
    pub streams: bool,
    /// What the compiler saw that this processor is known to get wrong, one
    /// a cause (cl plan-0727; super::notice): nothing of it changes a result.
    pub notices: Vec<super::notice::Notice>,
    /// Where the construct of each run-time cause first stands.
    pub(crate) sites: Vec<(u64, String)>,
}

impl std::fmt::Debug for Stylesheet {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Stylesheet({} templates, {} modes, {} functions, {} globals)", self.templates.len(), self.modes.len(), self.functions.len(), self.globals.len())
    }
}

// A compiled stylesheet crosses threads (it is compiled on the parser's
// stack) and outlives every document it is run over.
const _: () = {
    const fn assert_send_sync<T: Send + Sync + 'static>() {}
    assert_send_sync::<Stylesheet>();
};

impl Stylesheet {
    /// Every conformance notice of a run of this stylesheet that gave the
    /// notices RUN (an [`super::transform::Outcome`]'s): what the compiler saw,
    /// what the run met, and what serializing its results on this thread has
    /// met since, each cause once (cl plan-0727). Asked after the results are
    /// serialized.
    pub fn noticed(&self, run: &[super::notice::Notice]) -> Vec<super::notice::Notice> {
        let mut all = self.notices.clone();
        for n in run.iter().cloned().chain(super::notice::of_bits(xdm::notice::take(), &self.sites, &self.base)) {
            if !all.iter().any(|o| o.cause == n.cause) {
                all.push(n);
            }
        }
        all
    }

    /// The mode named NAME (the writer's form; "#unnamed" the unnamed one).
    pub fn mode_index(&self, name: &str) -> Option<usize> {
        self.modes.iter().position(|m| m.name == name)
    }
}
