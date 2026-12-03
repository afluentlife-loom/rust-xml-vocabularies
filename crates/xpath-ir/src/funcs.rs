//! The function library as the plan calls it: a name resolved at compile
//! time to a [`Builtin`] (its id in xdm-generated's FUNCTION_TABLE, which
//! decides XPST0017, and the body), and at evaluation one `match` over
//! the body, calling the kernel.
//!
//! Arguments go through the function conversion rules (XPath 3.1
//! §3.1.5.2) driven by the signature xdm-generated declares for the id,
//! where it declares one; a body whose signature is not declared converts
//! its own arguments, through the same helpers.

use crate::ctx::Cx;
use crate::plan::{not_yet_error, CompileError, Expr, LookupKey, ARRAY_NS, FN_NS, MAP_NS, MATH_NS};
use crate::types::{type_local, XS_NS};
use xdm::rt::{self, Arith, Cmp, DateField, DateKind, Item, Seq, StrType};
use xdm::duration::{DurKind, DurationValue};
use xdm::tree::QName;
use xdm::value::{Int, IntType};
use xdm::collation::Collation;
use xdm::{AtomicValue, XdmError, XdmResult};
use xdm_generated::atomic_types::atomic_type;
pub use xdm::rt::coerce::{cast_atomic, cast_atomic_ns, relabel};
use xdm::rt::coerce::{as_item, coerce_atomic as convert_atomic};
use xdm_generated::function_signatures_40::{FUNCTION_SIGNATURES_40, LEFT_OUT_SIGNATURES_40, VARIADIC_SIGNATURES_40};
use xdm_generated::function_table::{signature_of, FoLanguage, FunctionSignature, ItemType, Occurrence, SequenceType, FUNCTION_TABLE, VARIADIC_SIGNATURES};
pub use xdm::rt::coerce::Param;

pub const CODEPOINT: &str = "http://www.w3.org/2005/xpath-functions/collation/codepoint";

/// The statically known namespaces as the kernel's casts to xs:QName read
/// them: the predeclared prefixes of [`crate::plan::StaticContext`]'s
/// default, minus `xml`, which the kernel binds itself.
pub const STATIC_NS: rt::StaticNs<'static> = rt::StaticNs {
    bindings: &[
        ("fn", FN_NS),
        ("xs", XS_NS),
        ("map", MAP_NS),
        ("array", ARRAY_NS),
        ("math", crate::plan::MATH_NS),
        ("err", crate::plan::ERR_NS),
    ],
    default_element: None,
};

/// A resolved function: its id (the generated table's row) and its body.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Builtin {
    pub id: usize,
    pub arity: usize,
    pub body: F,
    /// Bit I set: argument I's conversion is the identity, proved when the
    /// call was planned (its static type already the parameter's, or the
    /// parameter item()*), and elided (plan-0134 H3, [`Builtin::with_elision`]).
    pub elide: u16,
}

/// The bodies, by name. One arm per function the kernel can answer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum F {
    True,
    False,
    Not,
    Boolean,
    Count,
    Empty,
    Exists,
    Reverse,
    Head,
    Tail,
    /// F&O 4.0's fn:foot, fn:characters and fn:is-NaN (cl plan-0341): rows a
    /// 4.0 static context alone has.
    Foot,
    Characters,
    IsNaN,
    /// F&O 4.0's fn:identity (cl plan-0534, decision 878): a 4.0 static
    /// context alone has it.
    Identity,
    /// F&O 4.0's fn:graphemes (cl plan-0346 G1): UAX #29's extended
    /// grapheme clusters, xdm::graphemes over the engine's tables.
    Graphemes,
    /// F&O 4.0's fn:char (cl plan-0346 G4): a code point, a backslash escape
    /// or an HTML reference name (xdm::html5_references).
    Char,
    /// F&O 4.0's subsequence family (cl plan-0346 G5): fn:items-at,
    /// fn:slice and array:slice, fn:replicate, and the three
    /// subsequence tests (0 starts, 1 ends, 2 contains).
    ItemsAt,
    Slice,
    ArraySlice,
    Replicate,
    SubsequenceTest(u8),
    /// F&O 4.0's equality family (cl plan-0346 G6): fn:all-equal,
    /// fn:all-different, fn:duplicate-values (fn:distinct-values' equality
    /// and collation) and fn:atomic-equal (the map's same-key).
    AllEqual,
    AllDifferent,
    DuplicateValues,
    AtomicEqual,
    /// F&O 4.0's string family (cl plan-0346 G7): fn:substring-before-last,
    /// fn:substring-after-last (a collation), fn:trim-space (its `side').
    SubstringBeforeLast,
    SubstringAfterLast,
    TrimSpace,
    Subsequence,
    Remove,
    InsertBefore,
    IndexOf,
    DistinctValues,
    ExactlyOne,
    ZeroOrOne,
    OneOrMore,
    Data,
    String,
    StringLength,
    Concat,
    Contains,
    StartsWith,
    EndsWith,
    Substring,
    SubstringBefore,
    SubstringAfter,
    UpperCase,
    LowerCase,
    NormalizeSpace,
    Translate,
    StringJoin,
    CodepointsToString,
    StringToCodepoints,
    Compare,
    CodepointEqual,
    Sum,
    Avg,
    Max,
    Min,
    Abs,
    Floor,
    Ceiling,
    Round,
    RoundHalfToEven,
    /// F&O 4.0's fn:round#3 (cl plan-0353 G1): a $mode of nine.
    RoundMode,
    /// An EXPath Binary 4.0 function, by its local name (crate::binary; cl
    /// plan-0353 G2).
    Binary(&'static str),
    Number,
    Position,
    Last,
    Name,
    LocalName,
    NamespaceUri,
    Root,
    Error,
    CurrentDateTime,
    CurrentDate,
    CurrentTime,
    FunctionName,
    FunctionArity,
    DeepEqual,
    DateComponent(DateKind, DateField),
    ImplicitTimezone,
    TimezoneFrom(DateKind),
    AdjustToTimezone(DateKind),
    DurationComponent(DurField),
    Matches,
    Replace,
    Tokenize,
    /// `xs:T(…)`: a cast to the atomic type named by its xs: local name.
    Construct(&'static str),
    MapSize,
    MapKeys,
    MapContains,
    MapGet,
    MapPut,
    MapRemove,
    MapEntry,
    MapMerge,
    ArraySize,
    ArrayGet,
    ArrayPut,
    ArrayAppend,
    ArrayHead,
    ArrayTail,
    ArrayReverse,
    ArraySubarray,
    ArrayRemove,
    ArrayInsertBefore,
    ArrayJoin,
    ArrayFlatten,
    FunctionLookup,
    QNameFn,
    FormatNumber,
    FormatInteger,
    FormatDt(DateKind),
    ForEach,
    Filter,
    /// F&O 4.0's fn:every and fn:some (plan-0099 S4).
    Every,
    SomeOf,
    FoldLeft,
    FoldRight,
    ForEachPair,
    Sort,
    Apply,
    ArrayForEach,
    ArrayFilter,
    ArrayFoldLeft,
    ArrayFoldRight,
    ArrayForEachPair,
    ArraySort,
    MapForEach,
    MapFind,
    ParseIetfDate,
    ContainsToken,
    CollationKey,
    Serialize,
    NormalizeUnicode,
    RandomNumberGenerator,
    LoadXqueryModule,
    Transform,
    ParseXml,
    ParseXmlFragment,
    AnalyzeString,
    Unordered,
    Trace,
    DefaultCollation,
    DefaultLanguage,
    // F&O 4.0's spec:fn-40#func-jkey “fn:jkey”, spec:fn-40#func-jvalue “fn:jvalue”
    // and spec:fn-40#func-array-of-members “array:of-members” over a kernel with no JNode (cl
    // plan-0234, David's decision 351): what reaches the body is what the
    // declared jnode()? / jnode()* lets through, the empty sequence
    JKey,
    /// fn:collation#1 (F&O 4.0; cl plan-0666).
    CollationOf,
    JValue,
    ArrayOfMembers,
    /// F&O 4.0's fn:siblings and fn:type-of over the items this port has,
    /// and fn:jtree, whose value is a JNode it has not (cl plan-0356 group
    /// F; decision 351).
    Siblings,
    TypeOf,
    AtomicTypeAnnotation,
    JTree,
    AvailableEnvironmentVariables,
    EnvironmentVariable,
    Doc,
    DocAvailable,
    UnparsedText,
    UnparsedTextLines,
    UnparsedTextAvailable,
    Collection,
    UriCollection,
    DocumentUri,
    BaseUri,
    StaticBaseUri,
    ResolveUri,
    EncodeForUri,
    IriToUri,
    EscapeHtmlUri,
    Innermost,
    Outermost,
    Lang,
    Id,
    ElementWithId,
    Idref,
    GenerateId,
    InScopePrefixes,
    NamespaceUriForPrefix,
    ResolveQName,
    NodeName,
    HasChildren,
    Nilled,
    Path,
    LocalNameFromQName,
    NamespaceUriFromQName,
    PrefixFromQName,
    DateTimeFn,
    ParseJson,
    JsonDoc,
    JsonToXml,
    XmlToJson,
    /// math:* (F&O 3.1 §4.8), by local name.
    Math(&'static str),
}

/// The prefix a namespace is conventionally written with, for messages and
/// bucket keys; `Q{uri}` for any other.
pub fn conventional_prefix(uri: &str) -> String {
    match uri {
        FN_NS => "fn".into(),
        XS_NS => "xs".into(),
        MAP_NS => "map".into(),
        ARRAY_NS => "array".into(),
        MATH_NS => "math".into(),
        crate::expath_binary_40::BINARY_NS => "bin".into(),
        other => format!("Q{{{other}}}"),
    }
}

/// Functions FUNCTION_TABLE has no row for that this crate answers:
/// (namespace, local name, arities). Their ids start at EXTRA_BASE, past
/// the table and below the closures'. fn:parse-ietf-date and
/// fn:random-number-generator were here while the table declared them
/// without a row; they have had rows since cl fe8d5646, and since 750c870b
/// parse-ietf-date#1 a signature row this list hid (plan-0093 S3).
pub const EXTRA_BASE: usize = 1 << 20;

/// The ids of EXPath Binary 4.0's rows (crate::expath_binary_40::SIGNATURES,
/// the engine's +BINARY-40-SIGNATURES+, one per arity): BINARY_BASE + the
/// row's index, past EXTRA's (cl plan-0353 G2).
pub const BINARY_BASE: usize = 1 << 21;

/// The id of the EXPath Binary row of that name and arity.
pub fn binary_id(local: &str, arity: usize) -> Option<usize> {
    crate::expath_binary_40::SIGNATURES.iter().position(|(l, s)| *l == local && s.params.len() == arity).map(|i| BINARY_BASE + i)
}

/// The EXPath Binary row of ID, if it is one.
fn binary_row(id: usize) -> Option<&'static (&'static str, FunctionSignature)> {
    id.checked_sub(BINARY_BASE).and_then(|i| crate::expath_binary_40::SIGNATURES.get(i))
}
pub const EXTRA: &[(&str, &str, usize, usize)] = &[(XS_NS, "error", 1, 1), (XS_NS, "numeric", 1, 1)];

/// The id of an EXTRA function of that name and arity.
pub fn extra_id(ns: &str, local: &str, arity: usize) -> Option<usize> {
    EXTRA.iter().position(|(n, l, lo, hi)| *n == ns && *l == local && (*lo..=*hi).contains(&arity)).map(|i| EXTRA_BASE + i)
}

/// The generated row for (NS, LOCAL) at ARITY in a 3.1 static context —
/// every static context this port builds (XPath 3.1, XQuery 3.1, XSLT
/// 3.0's XPath). A row F&O 4.0 alone declares (FoLanguage::Fo40Only:
/// doc#2, parse-xml#2, format-date#3, fn:void, …) is no function there:
/// XPath 3.1 §3.1.5 Static Function Calls, “If the expanded QName and
/// number of arguments in a static function call do not match the name
/// and arity of a function signature in the static context, a static error
/// is raised [err:XPST0017]”, and §3.1.6 the same for a named function
/// reference (plan-0049 R-R1, plan-0064 S3). The table's EngineOnly rows
/// stay: the CL engine answers them under 3.1 too.
pub fn function_id_31(ns: &str, local: &str, arity: usize) -> Option<usize> {
    function_id(ns, local, arity, false)
}

/// The generated row for (NS, LOCAL) at ARITY in the static context of
/// the language XP40 names: 3.1's ([`function_id_31`]), or 4.0's, where
/// every row is a function, F&O 4.0's own (FoLanguage::Fo40Only) with the
/// rest (plan-0099 S3; the case file's corpus decides, judge::Suite::xp40).
///
/// In 4.0 a function's ARITIES are F&O 4.0's where the identity row's are
/// 3.1's (plan-0108 S3, plan-0099 Q2): a variadic row is a function from
/// VARIADIC_SIGNATURES_40's minimum (fn:concat from 0, where the row starts
/// at 2), and an arity the 4.0 index carries a key for is the row of that
/// name (xs:T#0, the constructor on the context item, where the row is #1).
/// Neither gains a body: concat's is 3.1's, at most one item an argument,
/// and a constructor's has no arity 0 (NOT YET; plan-0099 Q1).
pub fn function_id(ns: &str, local: &str, arity: usize, xp40: bool) -> Option<usize> {
    let found = FUNCTION_TABLE.iter().position(|r| {
        r.namespace_uri == ns
            && r.local_name == local
            && r.min_arity <= arity
            && r.max_arity.map_or(true, |m| arity <= m)
            && (xp40 || r.language != FoLanguage::Fo40Only)
    });
    if found.is_some() || !xp40 {
        return found;
    }
    let named = |variadic: bool| FUNCTION_TABLE.iter().position(|r| r.namespace_uri == ns && r.local_name == local && r.max_arity.is_none() == variadic);
    let rule = key_of(ns, local, None)?;
    if let Some((_, v)) = VARIADIC_SIGNATURES_40.iter().find(|(k, _)| *k == rule) {
        return named(true).filter(|_| v.minimum_arity <= arity);
    }
    let key = key_of(ns, local, Some(arity))?;
    FUNCTION_SIGNATURES_40.binary_search_by(|(k, _)| k.cmp(&key.as_str())).ok().and(named(false))
}

/// The declared signature a call of function ID with ARITY arguments, or a
/// function item of it, reads (plan-0099 S3). In a 3.1 static context F&O
/// 3.1's row (FUNCTION_SIGNATURES, by id). In a 4.0 one, for a function
/// of fn:, xs:, map:, array: or math: (plan-0108 S3), F&O 4.0's (cl plan-0105's index, FUNCTION_SIGNATURES_40, by
/// [`signature_key`]), and NO ROW where that index has none: a key it
/// leaves out (LEFT_OUT_SIGNATURES_40, [`left_out_40`]) and one F&O 4.0
/// does not declare decide alike here. 3.1's row is not a call's fallback:
/// each left-out row names one narrower type where 4.0 admits more
/// (unparsed-text#2's xs:string encoding for 4.0's choice), so the body's
/// own checks decide, as they did for every function before cl plan-0087's
/// rows. A function item's type falls back otherwise ([`item_signature`]).
/// In 3.1 a function outside fn: has no row (the 3.1 table is fn:'s).
pub fn declared_signature(id: usize, xp40: bool) -> Option<&'static FunctionSignature> {
    // EXPath Binary's rows, the engine's own (cl plan-0353 G2)
    if let Some((_, s)) = binary_row(id) {
        return Some(s);
    }
    if !xp40 {
        return signature_of(id);
    }
    let key = signature_key(id, fixed_arity(id)?)?;
    FUNCTION_SIGNATURES_40.binary_search_by(|(k, _)| k.cmp(&key.as_str())).ok().map(|i| &FUNCTION_SIGNATURES_40[i].1)
}

/// The one arity of function ID's row (a generated row or an EXTRA), None
/// for a variadic one (fn:concat).
fn fixed_arity(id: usize) -> Option<usize> {
    if let Some((_, s)) = binary_row(id) {
        return Some(s.params.len());
    }
    if id >= EXTRA_BASE {
        return EXTRA.get(id - EXTRA_BASE).and_then(|(_, _, lo, hi)| (lo == hi).then_some(*lo));
    }
    FUNCTION_TABLE.get(id).and_then(|r| (r.max_arity == Some(r.min_arity)).then_some(r.min_arity))
}

/// A function's key in the signature tables (cl plan-0105, emitter version
/// 4): `prefix:local#arity' (`fn:abs#1', `map:get#2'), or `prefix:local'
/// for a variadic rule (`fn:concat'), the prefix F&O's for the id's
/// namespace. Before version 4 a key was `local#arity' and the tables held
/// fn: alone; a lookup that still built that compiles and finds nothing
/// (plan-0108 S1: 40 QT4 cases and fn-concat-18 went pass → fail).
pub fn signature_key(id: usize, arity: impl Into<Option<usize>>) -> Option<String> {
    let (ns, local) = id_name(id)?;
    key_of(ns, local, arity.into())
}

/// [`signature_key`] by name.
fn key_of(ns: &str, local: &str, arity: Option<usize>) -> Option<String> {
    let prefix = match ns {
        FN_NS => "fn",
        XS_NS => "xs",
        MAP_NS => "map",
        ARRAY_NS => "array",
        MATH_NS => "math",
        _ => return None,
    };
    Some(match arity {
        Some(n) => format!("{prefix}:{local}#{n}"),
        None => format!("{prefix}:{local}"),
    })
}

/// The declared signature a FUNCTION ITEM of ID is typed by (plan-0099
/// S3): [`declared_signature`], and in a 4.0 static context, where F&O
/// 4.0's index LEAVES THE KEY OUT (LEFT_OUT_SIGNATURES_40: a type no
/// ItemType case renders — a choice, a record, an enumeration, a JNode, or
/// node(), a 4.0 GNode), F&O 3.1's. For an item's type, unlike a call's
/// conversion, 3.1's row is the better approximation: no row types the item
/// function(item()*) as item()*, a supertype of nothing a test names; and
/// for a `gnode' row 3.1's node() is an XNode, this port's only node (cl
/// plan-0105 Q4). A key the index does not declare at all (an engine row,
/// XSLT's copy-of and snapshot) has no 4.0 row to approximate: none. Until
/// cl emitter version 4 an absent key was either, and plan-0099 S3 measured
/// the fallback over both alike; read by the set (plan-0108 S2) it decides
/// the same on every id a 4.0 context reaches.
pub fn item_signature(id: usize, xp40: bool) -> Option<&'static FunctionSignature> {
    declared_signature(id, xp40).or_else(|| if xp40 && left_out_40(id).is_some() { signature_of(id) } else { None })
}

/// Why F&O 4.0's index leaves function ID's key out, if it does
/// (LEFT_OUT_SIGNATURES_40's reasons: choice-type, record-ref, enum-type,
/// jnode-type, gnode); None for a key it carries or does not declare.
pub fn left_out_40(id: usize) -> Option<&'static str> {
    let key = signature_key(id, fixed_arity(id)?)?;
    LEFT_OUT_SIGNATURES_40.binary_search_by(|(k, _)| k.cmp(&key.as_str())).ok().map(|i| LEFT_OUT_SIGNATURES_40[i].1)
}

/// The 4.0 parameters whose declared type is a CHOICE holding a function
/// type, read as written at the call door (cl plan-0107 S2, plan-0114 S1):
/// (key, position from 0, F&O 4.0's declared type). The index leaves each
/// key out (`choice-type': no ItemType renders a choice), so the row is
/// carried here by hand, with F&O's text; of F&O 4.0's 27 choice-typed
/// parameters this is the one whose choice holds a function type
/// (plan-0114/s0-choices.txt), cl's `2 of 449 rows'. Every other choice is
/// the body's, as cl's %FN-40-CHECKABLE-TYPE leaves it NIL.
pub const FUNCTION_CHOICES_40: &[(&str, usize, &str)] = &[
    ("fn:replace#3", 2, REPLACEMENT_40),
    ("fn:replace#4", 2, REPLACEMENT_40),
];

/// fn:replace's $replacement in F&O 4.0 (fn-40@2026-10-28).
const REPLACEMENT_40: &str = "(xs:string | fn($match as xs:untypedAtomic, $groups as map((xs:integer | xs:string), xs:untypedAtomic)) as item()?)?";

/// The function alternative of the choice FUNCTION_CHOICES_40 declares at
/// POSITION of function ID's call in a 4.0 static context, if any:
/// fn:replace's `fn(xs:untypedAtomic, map((xs:integer | xs:string),
/// xs:untypedAtomic)) as item()?', its map's key read as xs:anyAtomicType
/// (this port's map test has one key type; the wider type can only find
/// fewer pairs disjoint, so it refuses nothing cl admits).
pub fn function_choice_40(id: usize, position: usize) -> Option<crate::types::FnSig> {
    use crate::types::{FnSig, ItemT, Occ, SeqType};
    // by name before any key is spelled: every call without a row asks
    let (_, local) = id_name(id)?;
    if !FUNCTION_CHOICES_40.iter().any(|(k, p, _)| *p == position && k.strip_prefix("fn:").and_then(|k| k.split_once('#')).is_some_and(|(l, _)| l == local)) {
        return None;
    }
    let key = signature_key(id, fixed_arity(id)?)?;
    let (_, _, text) = FUNCTION_CHOICES_40.iter().find(|(k, p, _)| *k == key && *p == position)?;
    debug_assert_eq!(*text, REPLACEMENT_40);
    let one = |item| SeqType { item: Some(item), occ: Occ::One };
    Some(FnSig {
        params: vec![one(ItemT::Atomic("untypedAtomic")), one(ItemT::Map(Some(Box::new((ItemT::Atomic("anyAtomicType"), one(ItemT::Atomic("untypedAtomic")))))))],
        result: SeqType { item: Some(ItemT::AnyItem), occ: Occ::Opt },
    })
}

/// A value for a choice of xs:string and the function type G at POSITION
/// (fn:replace's $replacement, 4.0 only), coerced as XPath 4.0's
/// spec:xpath-40#id-item-coercion-rules “Item Coercion Rules” try a choice's alternatives `in order, until an
/// alternative is found that does not result in a type error'. A function
/// or a map is no xs:string (atomizing it raises FOTY0013), so it is
/// coerced to G: refused when of higher arity than G or when a parameter
/// or the result is substantively disjoint ([`crate::ctx::refuse_disjoint_function`],
/// `When function types are used as alternatives in a choice item type,
/// the supplied function is coerced to the first alternative for which
/// coercion does not raise a type error'), and then the error is the
/// first alternative's, FOTY0013, as cl's CHOICE-TYPE-ERROR keeps it and
/// the compiled-regex record's replace field raises it (fn-regex-032). An
/// admitted function goes on to the body; any other item is xs:string's,
/// the body's own checks, as before.
fn convert_function_choice<'d>(v: Seq<'d>, g: &crate::types::FnSig, position: usize, d: &crate::ctx::Dyn<'d>) -> XdmResult<Seq<'d>> {
    for i in v.iter().filter(|i| matches!(i, Item::Function(_) | Item::Map(_))) {
        let refused = match crate::ctx::arity_of(i) {
            Some(n) if n > g.params.len() => Some(format!("of arity {n}, the alternative's {}", g.params.len())),
            _ => crate::ctx::refuse_disjoint_function(i, g, d).err().map(|e| e.message),
        };
        if let Some(why) = refused {
            return Err(XdmError::new(
                "FOTY0013",
                format!("argument {}: a function item cannot be atomized to the choice's first alternative, xs:string, and the function alternative refuses it ({why})", position + 1),
            ));
        }
    }
    Ok(v)
}

/// The variadic rule (fn:concat's) for function ID in the language XP40
/// names: F&O 3.1's from arity 2, xs:anyAtomicType?, or 4.0's from 0,
/// xs:anyAtomicType*.
pub fn variadic_signature(id: usize, xp40: bool) -> Option<&'static xdm_generated::function_table::VariadicSignature> {
    let key = signature_key(id, None)?;
    let rules = if xp40 { VARIADIC_SIGNATURES_40 } else { VARIADIC_SIGNATURES };
    rules.iter().find(|(n, _)| *n == key).map(|(_, v)| v)
}

/// A function id's (namespace, local name): a generated row, or an EXTRA.
pub fn id_name(id: usize) -> Option<(&'static str, &'static str)> {
    if let Some((local, _)) = binary_row(id) {
        return Some((crate::expath_binary_40::BINARY_NS, local));
    }
    if id >= EXTRA_BASE {
        return EXTRA.get(id - EXTRA_BASE).map(|(n, l, _, _)| (*n, *l));
    }
    FUNCTION_TABLE.get(id).map(|r| (r.namespace_uri, r.local_name))
}

/// A builtin's name as the meter's helpers name it (cl plan-0469): its
/// conventional prefix and its local name, both static.
fn running_name(id: usize) -> Option<(&'static str, &'static str)> {
    let (ns, local) = id_name(id)?;
    let prefix = match ns {
        FN_NS => "fn",
        XS_NS => "xs",
        MAP_NS => "map",
        ARRAY_NS => "array",
        MATH_NS => "math",
        crate::expath_binary_40::BINARY_NS => "bin",
        _ => return None,
    };
    Some((prefix, local))
}

/// A generated table row's name, `prefix:local`.
pub fn table_name(id: usize) -> String {
    id_name(id).map_or_else(|| format!("#{id}"), |(n, l)| format!("{}:{l}", conventional_prefix(n)))
}

/// One atomic key, as map:get and a map called as a function take it.
pub fn single_key(seq: &[Item<'_>], what: &str) -> XdmResult<AtomicValue> {
    match prim(atomize(seq.to_vec())?).as_slice() {
        [Item::Atomic(a)] => Ok(a.clone()),
        _ => Err(XdmError::new("XPTY0004", format!("{what}: the key is not one atomic value"))),
    }
}

/// One atomic value converted toward the type T by the function
/// conversion rules (untypedAtomic cast, numeric and URI promotion).
pub fn convert_atomic_to(a: AtomicValue, t: &str, xp40: bool) -> XdmResult<AtomicValue> {
    convert_atomic(a, t, xp40)
}

impl Builtin {
    /// The body for the generated row ID called with ARITY arguments, as a
    /// function item names it.
    pub fn from_id(id: usize, arity: usize) -> Option<Builtin> {
        let (ns, local) = id_name(id)?;
        Builtin::resolve(ns, local, arity, id)
    }

    /// The body for (NS, LOCAL, ARITY), whose generated id is ID; None
    /// when the kernel cannot answer it yet.
    pub fn resolve(ns: &str, local: &str, arity: usize, id: usize) -> Option<Builtin> {
        let body = if ns == XS_NS {
            // a constructor's body is arity 1's; 4.0's xs:T#0 has none here
            if arity != 1 {
                return None;
            }
            if let Some((l, _)) = LIST_TYPES.iter().find(|(l, _)| *l == local) {
                return Some(Builtin { id, arity, body: F::Construct(l), elide: 0 });
            }
            // XSD 1.1's xs:error and XPath's xs:numeric, outside the
            // generated atomic types
            match local {
                "error" => return Some(Builtin { id, arity, body: F::Construct("error"), elide: 0 }),
                "numeric" => return Some(Builtin { id, arity, body: F::Construct("numeric"), elide: 0 }),
                _ => {}
            }
            check_cast_target(atomic_type(local)?.name).ok()?;
            F::Construct(atomic_type(local)?.name)
        } else if ns == FN_NS {
            fn_body(local, arity)?
        } else if ns == MAP_NS {
            match (local, arity) {
                ("size", 1) => F::MapSize,
                ("keys", 1) => F::MapKeys,
                ("contains", 2) => F::MapContains,
                ("get", 2) => F::MapGet,
                ("put", 3) => F::MapPut,
                ("remove", 2) => F::MapRemove,
                ("entry", 2) => F::MapEntry,
                ("merge", 1 | 2) => F::MapMerge,
                ("for-each", 2) => F::MapForEach,
                ("find", 2) => F::MapFind,
                _ => return None,
            }
        } else if ns == MATH_NS {
            const MATH: &[(&str, usize)] = &[
                ("pi", 0),
                ("exp", 1),
                ("exp10", 1),
                ("log", 1),
                ("log10", 1),
                ("sqrt", 1),
                ("sin", 1),
                ("cos", 1),
                ("tan", 1),
                ("asin", 1),
                ("acos", 1),
                ("atan", 1),
                ("pow", 2),
                ("atan2", 2),
            ];
            let (name, _) = MATH.iter().find(|(n, a)| *n == local && *a == arity)?;
            F::Math(name)
        } else if ns == crate::expath_binary_40::BINARY_NS {
            // EXPath Binary 4.0 (cl plan-0353 G2): every row has its body
            let (l, _) = binary_row(id).filter(|(l, s)| *l == local && s.params.len() == arity)?;
            F::Binary(l)
        } else if ns == ARRAY_NS {
            match (local, arity) {
                ("size", 1) => F::ArraySize,
                ("get", 2) => F::ArrayGet,
                ("put", 3) => F::ArrayPut,
                ("append", 2) => F::ArrayAppend,
                ("head", 1) => F::ArrayHead,
                ("tail", 1) => F::ArrayTail,
                ("reverse", 1) => F::ArrayReverse,
                ("subarray", 2 | 3) => F::ArraySubarray,
                ("remove", 2) => F::ArrayRemove,
                ("insert-before", 3) => F::ArrayInsertBefore,
                ("join", 1) => F::ArrayJoin,
                ("flatten", 1) => F::ArrayFlatten,
                ("for-each", 2) => F::ArrayForEach,
                ("filter", 2) => F::ArrayFilter,
                ("fold-left", 3) => F::ArrayFoldLeft,
                ("fold-right", 3) => F::ArrayFoldRight,
                ("for-each-pair", 3) => F::ArrayForEachPair,
                ("sort", 1..=3) => F::ArraySort,
                ("of-members", 1) => F::ArrayOfMembers,
                ("slice", 1..=4) => F::ArraySlice,
                _ => return None,
            }
        } else {
            return None;
        };
        Some(Builtin { id, arity, body, elide: 0 })
    }

    /// Is argument I returned (some of) as it is — so its items keep their
    /// annotations? Every other argument is read as primitive values.
    fn passes_through(&self, i: usize) -> bool {
        use F::*;
        match self.body {
            Reverse | Head | Tail | Subsequence | ItemsAt | Slice | Replicate | Remove | ExactlyOne | ZeroOrOne | OneOrMore | Data | Construct(_) | Sum | Max | Min | Unordered | Trace => i == 0,
            // fn:type-of names a derived integer's own type (cl plan-0356)
            TypeOf => i == 0,
            // and fn:atomic-type-annotation its value's (cl plan-0368)
            AtomicTypeAnnotation => i == 0,
            InsertBefore => i == 0 || i == 2,
            // a map's and an array's values and members are kept as given
            MapSize | MapKeys | MapContains | MapGet | MapRemove | MapMerge | ArraySize | ArrayGet | ArrayHead | ArrayTail | ArrayReverse
            | ArraySubarray | ArraySlice | ArrayRemove | ArrayJoin | ArrayFlatten => i == 0,
            // the subsequence tests' items reach $compare as given
            SubsequenceTest(_) => true,
            MapPut => i == 0 || i == 2,
            MapEntry => i == 1,
            ArrayPut | ArrayInsertBefore => i == 0 || i == 2,
            ArrayAppend => true,
            // a higher-order function's sequences and function items are
            // passed on as they are
            ForEach | Filter | Every | SomeOf | FoldLeft | FoldRight | ForEachPair | Sort | Apply | ArrayForEach | ArrayFilter | ArrayFoldLeft | ArrayFoldRight
            | ArrayForEachPair | ArraySort | MapForEach | MapFind => true,
            // options maps, and the node xml-to-json reads
            ParseJson | JsonDoc | JsonToXml | XmlToJson => i == 1 || (self.body == XmlToJson && i == 0),
            _ => false,
        }
    }

    /// fn:position or fn:last: the focus's position or size.
    pub fn reads_position(&self) -> bool {
        matches!(self.body, F::Position | F::Last)
    }

    /// fn:string-length or fn:normalize-space: the zero-arity form reads
    /// fn:string(.), not `.'.
    pub fn takes_string_of_context(&self) -> bool {
        matches!(self.body, F::StringLength | F::NormalizeSpace)
    }

    pub fn uses_focus(&self) -> bool {
        matches!(self.body, F::Position | F::Last)
            || (self.arity == 0
                && matches!(
                    self.body,
                    F::String
                        | F::StringLength
                        | F::NormalizeSpace
                        | F::Number
                        | F::Name
                        | F::LocalName
                        | F::NamespaceUri
                        | F::Root
                        | F::Data
                        | F::DocumentUri
                        | F::BaseUri
                        | F::GenerateId
                        | F::NodeName
                        | F::HasChildren
                        | F::Nilled
                        | F::Path
                        | F::JKey
                        | F::JValue
                        | F::Siblings
                        | F::TrimSpace
                ))
            || (self.arity == 1 && matches!(self.body, F::Lang | F::Id | F::ElementWithId | F::Idref))
    }

    /// Does the body read the dynamic context beyond the focus — the
    /// clock, the implicit timezone, the environment's decimal formats or
    /// namespaces? Such a call is never folded into the plan.
    pub fn is_dynamic(&self) -> bool {
        matches!(
            self.body,
            F::CurrentDateTime
                // the module's declared functions (plan-0034 S2) and the
                // modules a case declares are the evaluation's
                | F::FunctionLookup
                | F::LoadXqueryModule
                | F::Transform
                | F::CurrentDate
                | F::CurrentTime
                | F::ImplicitTimezone
                | F::FormatNumber
                | F::Construct("QName")
                | F::Doc
                | F::DocAvailable
                | F::UnparsedText
                | F::UnparsedTextLines
                | F::UnparsedTextAvailable
                | F::Collection
                | F::UriCollection
                | F::StaticBaseUri
                | F::ResolveUri
                | F::JsonDoc
                | F::JsonToXml
                | F::ParseJson
                | F::ParseXml
                | F::ParseXmlFragment
                | F::AnalyzeString
                // the default collation and a relative collation URI's base
                | F::Compare
                | F::Contains
                | F::StartsWith
                | F::EndsWith
                | F::SubstringBefore
                | F::SubstringAfter
                | F::ContainsToken
                | F::CollationKey
                | F::DeepEqual
                | F::IndexOf
                | F::DistinctValues
                | F::AllEqual
                | F::AllDifferent
                | F::DuplicateValues
                | F::SubstringBeforeLast
                | F::SubstringAfterLast
                | F::Max
                | F::Min
                | F::Sort
                | F::DefaultCollation
                // the dynamic context's default language, a case's since cl
                // plan-0220 (cl plan-0234): folded, it was `en' whatever the
                // case set
                | F::DefaultLanguage
                // the dynamic context's environment variables, the run's since
                // cl plan-0249: folded, a call was () whatever the export carried
                | F::AvailableEnvironmentVariables
                | F::EnvironmentVariable
        )
            || (self.arity == 1 && matches!(self.body, F::AdjustToTimezone(_)))
    }

    /// `name#arity` as a function item.
    pub fn function_item<'d>(&self, arity: usize) -> Seq<'d> {
        let (ns, local) = id_name(self.id).expect("a resolved function's id");
        let prefix = match ns {
            XS_NS => "xs",
            MAP_NS => "map",
            ARRAY_NS => "array",
            _ => "fn",
        };
        let name = QName::new(Some(ns), Some(prefix), local);
        rt::function_item(self.id as u32, arity, Some(name), Vec::new())
    }

    pub fn call<'d>(&self, args: &[Expr], cx: &Cx<'_, 'd>) -> XdmResult<Seq<'d>> {
        let mut vals = Vec::with_capacity(args.len());
        for a in args {
            vals.push(a.eval(cx)?);
        }
        self.call_values(vals, cx)
    }

    /// The call with its arguments already evaluated: the conversion rules,
    /// then the body. EVERY declared row converts every argument by its
    /// parameter's declared type ([`params`]; plan-0134 S2: until then a
    /// row the export's index did not carry — 3.1's map:, array:, math: and
    /// fn:error rows, 4.0's left-out keys — handed the body its arguments as
    /// they were); an argument whose conversion the plan proved the identity
    /// is not converted again (`elide').
    pub fn call_values<'d>(&self, args: Vec<Seq<'d>>, cx: &Cx<'_, 'd>) -> XdmResult<Seq<'d>> {
        let mut vals = Vec::with_capacity(args.len());
        for (i, v) in args.into_iter().enumerate() {
            let v = if i < 16 && self.elide >> i & 1 == 1 { v } else { self.convert_arg(v, i, cx.dynx())? };
            vals.push(if self.passes_through(i) { v } else { prim(v) });
        }
        // a builtin that builds a result in proportion to its input asks
        // the meter for it first (cl plan-0458, decision 735); while a
        // limit is held it is named the builtin running, for the helpers
        // that ask and read the clock on its behalf (cl plan-0469)
        let meter = &cx.dynx().meter;
        let _running = if xdm::metered::limited() { running_name(self.id).map(|(p, l)| xdm::metered::Running::enter(p, l)) } else { None };
        if meter.asks() {
            if let Some((what, bytes)) = allocation(self.body, &vals) {
                meter.ask(bytes, what)?;
            }
        }
        meter.noted(body(self.body, &vals, cx))
    }

    /// Argument I of a call converted by its parameter's declared type: the
    /// row's ([`params`]), or the variadic rule's (fn:concat); a function
    /// with no declared row (an engine row, a constructor, §3.14.2's door)
    /// takes it as it is. The partial application's fixed arguments come
    /// here when it is made (XPath 3.1 §3.1.5.1, 4.0 spec:xpath-40#id-partial-function-application “Partial Function Application”).
    pub fn convert_arg<'d>(&self, v: Seq<'d>, i: usize, d: &crate::ctx::Dyn<'d>) -> XdmResult<Seq<'d>> {
        let xp40 = d.xp40.get();
        match params(self.id, xp40) {
            Some(ps) => match ps.get(i) {
                Some(p) => convert_param(v, p, self.id, i, d),
                None => Ok(v),
            },
            None => match variadic_signature(self.id, xp40) {
                Some(vs) => convert(v, &vs.param, i, d),
                None => Ok(v),
            },
        }
    }

    /// This call with each argument whose conversion is the identity marked
    /// to be elided (plan-0134 H3): the parameter item()*, or the
    /// argument's static type ([`static_type`]) the parameter's item type
    /// and within its occurrence.
    pub fn with_elision(mut self, args: &[Expr], xp40: bool) -> Builtin {
        let Some(ps) = params(self.id, xp40) else { return self };
        for (i, (a, p)) in args.iter().zip(ps).enumerate().take(16) {
            if let Param::Seq(st) = p {
                if statically_satisfies(a, st, xp40) {
                    self.elide |= 1 << i;
                }
            }
        }
        self
    }
}

/// One argument converted by its declared parameter P (argument I of
/// function ID): a SequenceType by [`convert`]; a choice by the kernel's
/// choice coercion (spec:xpath-40#id-item-coercion-rules “Item Coercion Rules”), then fn:replace's function
/// alternative by its carried function type (cl plan-0107); a type this
/// port cannot check (a JNode) as it is — no row with a body declares one.
fn convert_param<'d>(v: Seq<'d>, p: &Param, id: usize, i: usize, d: &crate::ctx::Dyn<'d>) -> XdmResult<Seq<'d>> {
    match p {
        Param::Seq(st) => convert(v, st, i, d),
        Param::Choice(alts, occ) => {
            let v = rt::coerce::coerce_choice(v, alts, *occ, i, d.xp40.get())?;
            match function_choice_40(id, i) {
                Some(g) => convert_function_choice(v, &g, i, d),
                None => Ok(v),
            }
        }
    }
}

/// Every parameter's declared type for a call of function ID in the
/// language XP40 names (plan-0134 S2), resolved once per id: the export's
/// index ([`declared_signature`]: FUNCTION_SIGNATURES under 3.1,
/// FUNCTION_SIGNATURES_40 under 4.0). Until cl plan-0234 (David's decision
/// 385) also the rows plan-0134 carried beside it (CARRIED_31, F&O 3.1's
/// map:, array:, math: and fn:error rows; CARRIED_40, the parameters of
/// 4.0's left-out keys), unreached since cl's emitter 5 carries them all (cl
/// plan-0219). None for a variadic rule (fn:concat, [`variadic_signature`])
/// and for a function F&O does not declare at that arity in that language
/// (an engine row; a constructor in 3.1, whose door is the cast's).
pub fn params(id: usize, xp40: bool) -> Option<&'static [Param]> {
    static P31: std::sync::OnceLock<Vec<Option<Box<[Param]>>>> = std::sync::OnceLock::new();
    static P40: std::sync::OnceLock<Vec<Option<Box<[Param]>>>> = std::sync::OnceLock::new();
    // EXPath Binary's rows (cl plan-0353 G2), past the table's ids
    static BIN: std::sync::OnceLock<Vec<Option<Box<[Param]>>>> = std::sync::OnceLock::new();
    if id >= BINARY_BASE {
        let rows = BIN.get_or_init(|| (0..crate::expath_binary_40::SIGNATURES.len()).map(|i| resolve_params(BINARY_BASE + i, xp40)).collect());
        return rows.get(id - BINARY_BASE)?.as_deref();
    }
    let table = if xp40 { &P40 } else { &P31 }.get_or_init(|| (0..FUNCTION_TABLE.len()).map(|id| resolve_params(id, xp40)).collect());
    table.get(id)?.as_deref()
}

fn resolve_params(id: usize, xp40: bool) -> Option<Box<[Param]>> {
    Some(declared_signature(id, xp40)?.params.iter().map(declared_param).collect())
}

/// One declared parameter as the call door converts by it. Since cl's
/// emitter 5 (cl plan-0149; taken by cl plan-0219) the export's 4.0 index
/// carries every key — the 82 it left out, whose parameters CARRIED_40
/// read by hand, now come typed — so the door reads its members: a choice
/// alternative by alternative ([`Param::Choice`], as CARRIED_40 did); an
/// enumeration, a labeled record, a keyed map, 4.0's node(), a JNode type
/// through the kernel's matching (xdm::rt::coerce) — a JNode type coerced
/// since cl plan-0234 (David's decision 351; UNCHECKED until then, as
/// CARRIED_40 read array:of-members' jnode()*), which in a kernel with no
/// JNode admits only the empty sequence. A labeled record is held to its
/// declared fields by the kernel's record test (xdm::rt::records, cl
/// plan-0234, David's decision 350: until then a map by its kind, CARRIED_40's
/// map(*)) — moving no verdict yet, as no body here takes a record.
fn declared_param(p: &SequenceType) -> Param {
    match p.item {
        ItemType::Choice(alts) => Param::Choice(alts, p.occurrence),
        _ => Param::Seq(*p),
    }
}

/// An expression's static type as far as the plan knows it without
/// inference: (item type, least and most items). A literal's, a cast's, a
/// string concatenation's, a comparison's, and a call's declared result
/// when it is atomic; None otherwise (plan-0134 H3).
pub fn static_type(e: &Expr, xp40: bool) -> Option<(ItemType, usize, usize)> {
    use crate::plan::Frozen;
    match e {
        Expr::Empty => Some((ItemType::EmptySequence, 0, 0)),
        Expr::Const(fs) => {
            let one = |f: &Frozen| -> Option<&'static str> {
                Some(match f {
                    Frozen::Str(_, t) => t.name().strip_prefix("xs:").unwrap_or("string"),
                    Frozen::Untyped(_) => "untypedAtomic",
                    Frozen::Boolean(_) => "boolean",
                    Frozen::Integer(_) | Frozen::BigInteger(_) => "integer",
                    Frozen::Decimal(..) => "decimal",
                    Frozen::Double(_) => "double",
                    Frozen::Date(_) => "date",
                    Frozen::Time(_) => "time",
                    Frozen::DateTime(_) => "dateTime",
                    Frozen::Other(_) => return None,
                })
            };
            let first = match fs.first() {
                None => return Some((ItemType::EmptySequence, 0, 0)),
                Some(f) => one(f)?,
            };
            fs.iter().all(|f| one(f) == Some(first)).then_some((ItemType::Atomic(first), fs.len(), fs.len()))
        }
        Expr::Cast { target, optional, .. } => Some((ItemType::Atomic(target), if *optional { 0 } else { 1 }, 1)),
        Expr::Concat(..) => Some((ItemType::Atomic("string"), 1, 1)),
        Expr::General(..) | Expr::GeneralBc(..) | Expr::GeneralRange { .. } | Expr::And(..) | Expr::Or(..) | Expr::InstanceOf(..) | Expr::Castable { .. } => Some((ItemType::Atomic("boolean"), 1, 1)),
        Expr::Value(..) | Expr::Node(..) => Some((ItemType::Atomic("boolean"), 0, 1)),
        Expr::Call(b, _) => {
            let r = declared_signature(b.id, xp40)?.result;
            let ItemType::Atomic(_) = r.item else { return None };
            let (lo, hi) = match r.occurrence {
                Occurrence::One => (1, 1),
                Occurrence::Optional => (0, 1),
                Occurrence::ZeroOrMore => (0, usize::MAX),
                Occurrence::OneOrMore => (1, usize::MAX),
            };
            Some((r.item, lo, hi))
        }
        _ => None,
    }
}

/// Does E's static type prove its conversion to ST the identity?
fn statically_satisfies(e: &Expr, st: &SequenceType, xp40: bool) -> bool {
    if st.item == ItemType::AnyItem && st.occurrence == Occurrence::ZeroOrMore {
        return true;
    }
    let Some((item, lo, hi)) = static_type(e, xp40) else { return false };
    let occurs = match st.occurrence {
        Occurrence::One => lo == 1 && hi == 1,
        Occurrence::Optional => hi <= 1,
        Occurrence::ZeroOrMore => true,
        Occurrence::OneOrMore => lo >= 1,
    };
    occurs
        && match (st.item, item) {
            (ItemType::AnyItem, _) => true,
            (_, ItemType::EmptySequence) => hi == 0,
            (ItemType::Atomic(t), ItemType::Atomic(s)) => s != "untypedAtomic" && (t == "anyAtomicType" || xdm_generated::atomic_types::is_subtype(s, t) || (t == "numeric" && ["double", "float", "decimal"].iter().any(|n| xdm_generated::atomic_types::is_subtype(s, n)))),
            _ => false,
        }
}

fn fn_body(local: &str, arity: usize) -> Option<F> {
    use F::*;
    Some(match (local, arity) {
        ("true", 0) => True,
        ("false", 0) => False,
        ("not", 1) => Not,
        ("boolean", 1) => Boolean,
        ("count", 1) => Count,
        ("empty", 1) => Empty,
        ("exists", 1) => Exists,
        ("reverse", 1) => Reverse,
        ("head", 1) => Head,
        ("tail", 1) => Tail,
        ("foot", 1) => Foot,
        ("identity", 1) => Identity,
        ("characters", 1) => Characters,
        ("is-NaN", 1) => IsNaN,
        ("graphemes", 1) => Graphemes,
        ("char", 1) => Char,
        ("items-at", 2) => ItemsAt,
        ("slice", 1..=4) => Slice,
        ("replicate", 2) => Replicate,
        ("starts-with-subsequence", 2 | 3) => SubsequenceTest(0),
        ("ends-with-subsequence", 2 | 3) => SubsequenceTest(1),
        ("contains-subsequence", 2 | 3) => SubsequenceTest(2),
        ("all-equal", 1 | 2) => AllEqual,
        ("all-different", 1 | 2) => AllDifferent,
        ("duplicate-values", 1 | 2) => DuplicateValues,
        ("atomic-equal", 2) => AtomicEqual,
        ("substring-before-last", 2 | 3) => SubstringBeforeLast,
        ("substring-after-last", 2 | 3) => SubstringAfterLast,
        ("trim-space", 0..=2) => TrimSpace,
        ("subsequence", 2 | 3) => Subsequence,
        ("remove", 2) => Remove,
        ("insert-before", 3) => InsertBefore,
        ("index-of", 2 | 3) => IndexOf,
        ("distinct-values", 1 | 2) => DistinctValues,
        ("exactly-one", 1) => ExactlyOne,
        ("zero-or-one", 1) => ZeroOrOne,
        ("one-or-more", 1) => OneOrMore,
        ("data", 0 | 1) => Data,
        ("string", 0 | 1) => String,
        ("string-length", 0 | 1) => StringLength,
        ("concat", _) => Concat,
        ("contains", 2 | 3) => Contains,
        ("starts-with", 2 | 3) => StartsWith,
        ("ends-with", 2 | 3) => EndsWith,
        ("substring", 2 | 3) => Substring,
        ("substring-before", 2 | 3) => SubstringBefore,
        ("substring-after", 2 | 3) => SubstringAfter,
        ("upper-case", 1) => UpperCase,
        ("lower-case", 1) => LowerCase,
        ("normalize-space", 0 | 1) => NormalizeSpace,
        ("translate", 3) => Translate,
        ("string-join", 1 | 2) => StringJoin,
        ("codepoints-to-string", 1) => CodepointsToString,
        ("string-to-codepoints", 1) => StringToCodepoints,
        ("compare", 2 | 3) => Compare,
        ("codepoint-equal", 2) => CodepointEqual,
        ("sum", 1 | 2) => Sum,
        ("avg", 1) => Avg,
        ("max", 1 | 2) => Max,
        ("min", 1 | 2) => Min,
        ("abs", 1) => Abs,
        ("floor", 1) => Floor,
        ("ceiling", 1) => Ceiling,
        ("round", 1 | 2) => Round,
        ("round", 3) => RoundMode,
        ("round-half-to-even", 1 | 2) => RoundHalfToEven,
        ("number", 0 | 1) => Number,
        ("position", 0) => Position,
        ("last", 0) => Last,
        ("name", 0 | 1) => Name,
        ("local-name", 0 | 1) => LocalName,
        ("namespace-uri", 0 | 1) => NamespaceUri,
        ("root", 0 | 1) => Root,
        ("error", 0..=3) => Error,
        ("current-dateTime", 0) => CurrentDateTime,
        ("current-date", 0) => CurrentDate,
        ("current-time", 0) => CurrentTime,
        ("function-name", 1) => FunctionName,
        ("function-arity", 1) => FunctionArity,
        ("deep-equal", 2 | 3) => DeepEqual,
        ("function-lookup", 2) => FunctionLookup,
        ("format-number", 2 | 3) => FormatNumber,
        ("format-integer", 2 | 3) => FormatInteger,
        ("for-each", 2) => ForEach,
        ("filter", 2) => Filter,
        ("every", 1 | 2) => Every,
        ("some", 1 | 2) => SomeOf,
        ("fold-left", 3) => FoldLeft,
        ("fold-right", 3) => FoldRight,
        ("for-each-pair", 3) => ForEachPair,
        ("sort", 1..=3) => Sort,
        ("apply", 2) => Apply,
        ("innermost", 1) => Innermost,
        ("outermost", 1) => Outermost,
        ("lang", 1 | 2) => Lang,
        ("id", 1 | 2) => Id,
        ("element-with-id", 1 | 2) => ElementWithId,
        ("idref", 1 | 2) => Idref,
        ("generate-id", 0 | 1) => GenerateId,
        ("in-scope-prefixes", 1) => InScopePrefixes,
        ("namespace-uri-for-prefix", 2) => NamespaceUriForPrefix,
        ("resolve-QName", 2) => ResolveQName,
        ("node-name", 0 | 1) => NodeName,
        ("has-children", 0 | 1) => HasChildren,
        ("nilled", 0 | 1) => Nilled,
        ("path", 0 | 1) => Path,
        ("local-name-from-QName", 1) => LocalNameFromQName,
        ("namespace-uri-from-QName", 1) => NamespaceUriFromQName,
        ("prefix-from-QName", 1) => PrefixFromQName,
        ("dateTime", 2) => DateTimeFn,
        ("parse-ietf-date", 1) => ParseIetfDate,
        ("contains-token", 2 | 3) => ContainsToken,
        ("collation-key", 1 | 2) => CollationKey,
        ("serialize", 1 | 2) => Serialize,
        ("normalize-unicode", 1 | 2) => NormalizeUnicode,
        ("random-number-generator", 0 | 1) => RandomNumberGenerator,
        ("load-xquery-module", 1 | 2) => LoadXqueryModule,
        ("transform", 1) => Transform,
        ("parse-xml", 1) => ParseXml,
        ("parse-xml-fragment", 1) => ParseXmlFragment,
        ("analyze-string", 2 | 3) => AnalyzeString,
        ("unordered", 1) => Unordered,
        ("trace", 1 | 2) => Trace,
        ("default-collation", 0) => DefaultCollation,
        ("default-language", 0) => DefaultLanguage,
        ("jkey", 0 | 1) => JKey,
        ("collation", 1) => CollationOf,
        ("jvalue", 0 | 1) => JValue,
        ("siblings", 0 | 1) => Siblings,
        ("type-of", 1) => TypeOf,
        ("atomic-type-annotation", 1) => AtomicTypeAnnotation,
        ("jtree", 1) => JTree,
        ("available-environment-variables", 0) => AvailableEnvironmentVariables,
        ("environment-variable", 1) => EnvironmentVariable,
        ("parse-json", 1 | 2) => ParseJson,
        ("json-doc", 1 | 2) => JsonDoc,
        ("json-to-xml", 1 | 2) => JsonToXml,
        ("xml-to-json", 1 | 2) => XmlToJson,
        ("doc", 1) => Doc,
        ("doc-available", 1) => DocAvailable,
        ("unparsed-text", 1 | 2) => UnparsedText,
        ("unparsed-text-lines", 1 | 2) => UnparsedTextLines,
        ("unparsed-text-available", 1 | 2) => UnparsedTextAvailable,
        ("collection", 0 | 1) => Collection,
        ("uri-collection", 0 | 1) => UriCollection,
        ("document-uri", 0 | 1) => DocumentUri,
        ("base-uri", 0 | 1) => BaseUri,
        ("static-base-uri", 0) => StaticBaseUri,
        ("resolve-uri", 1 | 2) => ResolveUri,
        ("encode-for-uri", 1) => EncodeForUri,
        ("iri-to-uri", 1) => IriToUri,
        ("escape-html-uri", 1) => EscapeHtmlUri,
        ("format-date", 2 | 5) => FormatDt(DateKind::Date),
        ("format-time", 2 | 5) => FormatDt(DateKind::Time),
        ("format-dateTime", 2 | 5) => FormatDt(DateKind::DateTime),
        ("QName", 2) => QNameFn,
        ("matches", 2 | 3) => Matches,
        ("replace", 3 | 4) => Replace,
        ("tokenize", 1..=3) => Tokenize,
        ("implicit-timezone", 0) => ImplicitTimezone,
        ("timezone-from-date", 1) => TimezoneFrom(DateKind::Date),
        ("timezone-from-time", 1) => TimezoneFrom(DateKind::Time),
        ("timezone-from-dateTime", 1) => TimezoneFrom(DateKind::DateTime),
        ("adjust-date-to-timezone", 1 | 2) => AdjustToTimezone(DateKind::Date),
        ("adjust-time-to-timezone", 1 | 2) => AdjustToTimezone(DateKind::Time),
        ("adjust-dateTime-to-timezone", 1 | 2) => AdjustToTimezone(DateKind::DateTime),
        ("years-from-duration", 1) => DurationComponent(DurField::Years),
        ("months-from-duration", 1) => DurationComponent(DurField::Months),
        ("days-from-duration", 1) => DurationComponent(DurField::Days),
        ("hours-from-duration", 1) => DurationComponent(DurField::Hours),
        ("minutes-from-duration", 1) => DurationComponent(DurField::Minutes),
        ("seconds-from-duration", 1) => DurationComponent(DurField::Seconds),
        (l, 1) => {
            let (kind, field) = match l {
                "year-from-date" => (DateKind::Date, DateField::Year),
                "month-from-date" => (DateKind::Date, DateField::Month),
                "day-from-date" => (DateKind::Date, DateField::Day),
                "year-from-dateTime" => (DateKind::DateTime, DateField::Year),
                "month-from-dateTime" => (DateKind::DateTime, DateField::Month),
                "day-from-dateTime" => (DateKind::DateTime, DateField::Day),
                "hours-from-dateTime" => (DateKind::DateTime, DateField::Hours),
                "minutes-from-dateTime" => (DateKind::DateTime, DateField::Minutes),
                "seconds-from-dateTime" => (DateKind::DateTime, DateField::Seconds),
                "hours-from-time" => (DateKind::Time, DateField::Hours),
                "minutes-from-time" => (DateKind::Time, DateField::Minutes),
                "seconds-from-time" => (DateKind::Time, DateField::Seconds),
                _ => return None,
            };
            DateComponent(kind, field)
        }
        _ => return None,
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DurField {
    Years,
    Months,
    Days,
    Hours,
    Minutes,
    Seconds,
}

/// The implicit timezone (F&O 3.1 §9.1): the host clock's, pinned with the
/// current instant (xdm::rt::implicit_timezone_minutes; UTC from every
/// host the kernel gives, as the engine's; cl plan-0559).
fn implicit_tz_minutes() -> i16 {
    rt::implicit_timezone_minutes()
}

fn duration_arg(seq: &[Item<'_>], what: &str) -> XdmResult<Option<DurationValue>> {
    match seq {
        [] => Ok(None),
        [Item::Atomic(AtomicValue::Duration(d))] => Ok(Some(*d)),
        [other] => Err(XdmError::new("XPTY0004", format!("{what}: {} is not a duration", item_type_name(other)))),
        _ => Err(XdmError::new("XPTY0004", format!("{what}: more than one item"))),
    }
}

/// A date, time or dateTime argument. Every function that reads one
/// (timezone-from-*, adjust-*-to-timezone, format-date/time/dateTime) has
/// its signature row since cl 750c870b, which casts an untypedAtomic before
/// the body runs (plan-0093 S2).
fn temporal_arg(seq: &[Item<'_>], kind: DateKind, what: &str) -> XdmResult<Option<xdm::value::DateTimeValue>> {
    let v = match seq {
        [] => return Ok(None),
        [one] => one.atomize()?,
        _ => return Err(XdmError::new("XPTY0004", format!("{what}: more than one item"))),
    };
    match (kind, v) {
        (DateKind::Date, AtomicValue::Date(d)) | (DateKind::Time, AtomicValue::Time(d)) | (DateKind::DateTime, AtomicValue::DateTime(d)) => Ok(Some(d)),
        (_, other) => Err(XdmError::new("XPTY0004", format!("{what}: {} is not the expected type", other.type_name()))),
    }
}

fn wrap(kind: DateKind, v: xdm::value::DateTimeValue) -> AtomicValue {
    match kind {
        DateKind::Date => AtomicValue::Date(v),
        DateKind::Time => AtomicValue::Time(v),
        DateKind::DateTime => AtomicValue::DateTime(v),
    }
}

/// fn:adjust-*-to-timezone (F&O 3.1 §9.6): TZ None removes the timezone,
/// Some(m) puts the value in timezone m — the same instant when it had a
/// timezone, the same local time when it had none.
fn adjust(kind: DateKind, v: xdm::value::DateTimeValue, tz: Option<i16>) -> XdmResult<AtomicValue> {
    let Some(target) = tz else {
        return Ok(wrap(kind, xdm::value::DateTimeValue { tz: None, ..v }));
    };
    let Some(current) = v.tz else {
        return Ok(wrap(kind, xdm::value::DateTimeValue { tz: Some(target), ..v }));
    };
    let shift = DurationValue::new(0, (target - current) as i128 * 60 * xdm::duration::NANOS, DurKind::DayTime)?;
    let moved = xdm::duration::shift(&v, &shift, false, kind == DateKind::Time, "fn:adjust-to-timezone")?;
    let moved = xdm::value::DateTimeValue { tz: Some(target), ..moved };
    Ok(wrap(kind, if kind == DateKind::Date { xdm::value::DateTimeValue { hour: 0, minute: 0, second: 0, fraction: 0.0, ..moved } } else { moved }))
}

/// A timezone argument: a dayTimeDuration of whole minutes within ±14:00,
/// else FODT0003.
fn timezone_minutes(d: &DurationValue) -> XdmResult<i16> {
    let n = d.nanos;
    let minute = 60 * xdm::duration::NANOS;
    if d.kind != DurKind::DayTime || n % minute != 0 || (n / minute).abs() > 14 * 60 {
        return Err(XdmError::new("FODT0003", format!("{} is not a valid timezone", d.canonical())));
    }
    Ok((n / minute) as i16)
}

/// The decimal format fn:format-number's third argument NAME names (F&O
/// 3.1 §4.7.2): after trimming, an EQName — `Q{uri}local`, a lexical QName
/// whose prefix the static context binds, or an NCName in no namespace —
/// matched by expanded name against the environment's formats; absent or
/// empty, the unnamed format. FODF1280 for anything else.
fn decimal_format(name: Option<&[Item<'_>]>, cx: &Cx<'_, '_>) -> XdmResult<crate::fmtnum::DecimalFormat> {
    let formats = cx.dynx().decimal_formats.borrow();
    let unnamed = || formats.iter().find(|(n, _)| n.is_none()).map(|(_, f)| f.clone()).unwrap_or_default();
    let text = match name {
        None | Some([]) => return Ok(unnamed()),
        Some([one]) => one.string_value()?,
        Some(_) => return Err(XdmError::new("XPTY0004", "fn:format-number: more than one decimal-format name")),
    };
    let s = text.trim_matches(|c| matches!(c, ' ' | '\t' | '\n' | '\r'));
    if s.is_empty() {
        return Ok(unnamed());
    }
    let refuse = |why: &str| XdmError::new("FODF1280", format!("fn:format-number: decimal-format name \"{s}\" {why}"));
    let key = if let Some(rest) = s.strip_prefix("Q{") {
        match rest.split_once('}') {
            Some((uri, local)) if rt::is_ncname(local) => format!("Q{{{uri}}}{local}"),
            _ => return Err(refuse("is not an EQName")),
        }
    } else {
        let (prefix, local) = match s.split_once(':') {
            Some((p, l)) => (Some(p), l),
            None => (None, s),
        };
        if !rt::is_ncname(local) || prefix.is_some_and(|p| !rt::is_ncname(p)) {
            return Err(refuse("is not an EQName"));
        }
        let uri = match prefix {
            None => String::new(),
            Some(p) => cx.static_ns(|ns| ns.bindings.iter().find(|(bp, _)| *bp == p).map(|(_, u)| u.to_string()).or_else(|| (p == "xml").then(|| crate::plan::XML_NS.to_string()))).ok_or_else(|| refuse("has an unbound prefix"))?,
        };
        format!("Q{{{uri}}}{local}")
    };
    formats.iter().find(|(n, _)| n.as_deref() == Some(key.as_str())).map(|(_, f)| f.clone()).ok_or_else(|| refuse("names no decimal format"))
}

/// One xs:string argument (a string, untypedAtomic or anyURI), XPTY0004
/// for anything else.
fn string_param(seq: &[Item<'_>], what: &str) -> XdmResult<String> {
    match seq {
        [Item::Atomic(a @ (AtomicValue::String(..) | AtomicValue::UntypedAtomic(_) | AtomicValue::AnyUri(_)))] => Ok(a.string_value()),
        // a node atomizes to its typed value, untypedAtomic in an untyped
        // tree, which the function conversion rules cast to xs:string
        [Item::Node(n)] => Ok(n.string_value()),
        _ => Err(XdmError::new("XPTY0004", format!("{what} is not one xs:string"))),
    }
}

/// A date, time or dateTime V moved to the timezone OFFSET (minutes).
pub fn adjust_to(v: &AtomicValue, offset: i64) -> XdmResult<AtomicValue> {
    let (kind, d) = match v {
        AtomicValue::Date(d) => (DateKind::Date, d),
        AtomicValue::Time(d) => (DateKind::Time, d),
        AtomicValue::DateTime(d) => (DateKind::DateTime, d),
        other => return Err(XdmError::new("XPTY0004", format!("{} is not a date or time", other.type_name()))),
    };
    adjust(kind, *d, Some(offset as i16))
}

/// fn:max and fn:min (F&O 3.1 §14.4.3-4): untypedAtomic read as
/// xs:double (FORG0001 when it is none); the values converted to their
/// least common type by promotion and subtype substitution — anyURI with a
/// string a string, an integer with a decimal a decimal, any number with a
/// float or double that — and the winner returned in it, or as it is when
/// every value has its type (max(xs:unsignedShort(1)) is an
/// xs:unsignedShort); NaN wins; a type with no order (a duration, a QName,
/// a gregorian, the binaries mixed with others) FORG0006.
fn min_max<'d>(seq: &[Item<'d>], max: bool, coll: Option<&Collation>) -> XdmResult<Seq<'d>> {
    let what = if max { "fn:max" } else { "fn:min" };
    let mut vals: Vec<AtomicValue> = Vec::with_capacity(seq.len());
    for i in atomize(seq.to_vec())? {
        let Item::Atomic(a) = i else { unreachable!("atomized") };
        vals.push(match a {
            AtomicValue::UntypedAtomic(_) => cast_atomic(a, "double")?,
            a => a,
        });
    }
    if vals.is_empty() {
        return Ok(Vec::new());
    }
    let family = |a: &AtomicValue| -> &'static str {
        match a.clone().primitive() {
            AtomicValue::Integer(_) | AtomicValue::Decimal(_) | AtomicValue::Float(_) | AtomicValue::Double(_) => "number",
            AtomicValue::String(..) | AtomicValue::AnyUri(_) => "string",
            AtomicValue::Boolean(_) => "boolean",
            AtomicValue::Date(_) => "date",
            AtomicValue::Time(_) => "time",
            AtomicValue::DateTime(_) => "dateTime",
            AtomicValue::Duration(d) if d.kind == DurKind::YearMonth => "yearMonthDuration",
            AtomicValue::Duration(d) if d.kind == DurKind::DayTime => "dayTimeDuration",
            AtomicValue::HexBinary(_) => "hexBinary",
            AtomicValue::Base64Binary(_) => "base64Binary",
            _ => "",
        }
    };
    let f0 = family(&vals[0]);
    if f0.is_empty() || vals.iter().any(|v| family(v) != f0) {
        return Err(XdmError::new("FORG0006", format!("{what}: values of no common ordered type")));
    }
    // the least common type, when the values' types differ
    let same = vals.iter().all(|v| v.type_name() == vals[0].type_name());
    if !same {
        let has = |t: &str| vals.iter().any(|v| type_local(&v.clone().primitive()) == t);
        let target = match f0 {
            "string" => Some("string"),
            "number" if has("double") => Some("double"),
            "number" if has("float") => Some("float"),
            "number" if has("decimal") => Some("decimal"),
            // integers of several subtypes: as they are (an instance of
            // each common supertype), compared as integers
            _ => None,
        };
        if let Some(t) = target {
            vals = vals.into_iter().map(|v| convert_atomic(v.primitive(), t, false).or_else(|_| cast_atomic(AtomicValue::string(""), t))).collect::<XdmResult<_>>()?;
        }
    }
    let nan = |v: &AtomicValue| matches!(v, AtomicValue::Double(d) if d.is_nan()) || matches!(v, AtomicValue::Float(f) if f.is_nan());
    if let Some(n) = vals.iter().find(|v| nan(v)) {
        return Ok(vec![Item::Atomic(n.clone())]);
    }
    let mut best = 0;
    for i in 1..vals.len() {
        let better = rt::value_compare_in(&[Item::Atomic(vals[i].clone().primitive())], &[Item::Atomic(vals[best].clone().primitive())], if max { Cmp::Gt } else { Cmp::Lt }, coll)?;
        if matches!(better.as_slice(), [Item::Atomic(AtomicValue::Boolean(true))]) {
            best = i;
        }
    }
    Ok(vec![Item::Atomic(vals.swap_remove(best))])
}

/// fn:QName (F&O 3.1 §10.1.2): a lexical QName and the namespace it is in;
/// FOCA0002 for a lexical form that is not one, or a prefix with no URI.
pub fn make_qname(uri: &str, lex: &str) -> XdmResult<QName> {
    let (prefix, local) = match lex.split_once(':') {
        Some((p, l)) => (Some(p), l),
        None => (None, lex),
    };
    if !rt::is_ncname(local) || prefix.is_some_and(|p| !rt::is_ncname(p)) {
        return Err(XdmError::new("FOCA0002", format!("fn:QName: \"{lex}\" is not a lexical QName")));
    }
    if prefix.is_some() && uri.is_empty() {
        return Err(XdmError::new("FOCA0002", format!("fn:QName: \"{lex}\" has a prefix and no namespace")));
    }
    Ok(QName::new(if uri.is_empty() { None } else { Some(uri) }, prefix, local))
}

/// fn:function-lookup (F&O 3.1 §16.1.1): the function the static context
/// names by NAME and ARITY as an item, the empty sequence when there is
/// none; a focus-dependent one captures the focus of this call. A function
/// the table declares that the kernel has no body for is not yet.
fn function_lookup<'d>(name: &[Item<'d>], arity: &[Item<'d>], cx: &Cx<'_, 'd>) -> XdmResult<Seq<'d>> {
    let q = match name {
        [Item::Atomic(AtomicValue::QName(q))] => q.clone(),
        _ => return Err(XdmError::new("XPTY0004", "fn:function-lookup: the name is not one xs:QName")),
    };
    let n = match prim(arity.to_vec()).as_slice() {
        // an arity past usize names no function either
        [Item::Atomic(AtomicValue::Integer(i))] => match i.to_i64() {
            Some(n) if n >= 0 => n as usize,
            _ => return Ok(Vec::new()),
        },
        _ => return Err(XdmError::new("XPTY0004", "fn:function-lookup: the arity is not one xs:integer")),
    };
    let ns = q.namespace.as_deref().unwrap_or("");
    // a function the query's module declares (XQuery 3.1 §4.18; its
    // %private ones are in its own static context too)
    let user = {
        let user = cx.dynx().user.borrow();
        user.iter().find(|u| u.uri == ns && u.local == q.local.as_ref() && u.f.params.len() == n).map(|u| (std::sync::Arc::clone(&u.f), QName::new(Some(&u.uri), u.prefix.as_deref(), &u.local)))
    };
    if let Some((f, name)) = user {
        let id = cx.dynx().register(crate::ctx::Closure::Inline(f));
        return Ok(rt::function_item(id, n, Some(name), Vec::new()));
    }
    let declared = xdm_generated::function_table::DECLARED_NOT_IMPLEMENTED.iter().any(|(u, names)| *u == ns && names.contains(&q.local.as_ref()));
    if declared && extra_id(ns, &q.local, n).is_none() {
        return Err(not_yet_error("missing function", format!("{}:{}#{n} (declared, not implemented)", conventional_prefix(ns), q.local)));
    }
    if ns == FN_NS && crate::plan::XSLT_ONLY.contains(&q.local.as_ref()) {
        return Ok(Vec::new());
    }
    let Some(id) = extra_id(ns, &q.local, n).or_else(|| function_id(ns, &q.local, n, cx.dynx().xp40.get())) else { return Ok(Vec::new()) };
    let b = Builtin::from_id(id, n).ok_or_else(|| not_yet_error("missing function", format!("{}#{n}", table_name(id))))?;
    let mut item = b.function_item(n);
    if b.uses_focus() {
        capture_focus(&mut item, &cx.focus);
    }
    Ok(item)
}

/// A focus-dependent function item captures the focus it is made in (XPath
/// 3.1 §3.1.6): the context item, position and size, read back by
/// [`crate::ctx::call_item`]. An absent focus captures nothing.
pub fn capture_focus<'d>(item: &mut Seq<'d>, focus: &rt::Focus<'d>) {
    if let (Some(Item::Function(fi)), Some(c)) = (item.first_mut(), &focus.item) {
        std::rc::Rc::make_mut(fi).captured = vec![vec![c.clone()], rt::integer(focus.position as i64), rt::integer(focus.size as i64)];
    }
}

/// fn:sum (F&O 3.1 §14.4.5): the kernel's over numbers; over durations of
/// one totally ordered subtype, their sum; a mixture FORG0006.
fn sum<'d>(seq: &[Item<'d>]) -> XdmResult<Seq<'d>> {
    // one number is its own sum, annotation and all (K2-SeqSUMFunc-4:
    // sum(xs:unsignedShort("1")) instance of xs:unsignedShort)
    if let [Item::Atomic(AtomicValue::DerivedInteger(..))] = seq {
        return Ok(seq.to_vec());
    }
    let seq = &*prim_ref(seq);
    if !seq.iter().any(|i| matches!(i, Item::Atomic(AtomicValue::Duration(_)))) {
        return rt::fn_sum_body(seq);
    }
    let mut total: Option<DurationValue> = None;
    for i in seq {
        let Item::Atomic(AtomicValue::Duration(d)) = i else {
            return Err(XdmError::new("FORG0006", "fn:sum over durations mixed with other values"));
        };
        total = Some(match total {
            None if d.kind == DurKind::Duration => return Err(XdmError::new("FORG0006", "fn:sum over xs:duration")),
            None => *d,
            Some(t) => xdm::duration::add(&t, d, false, "fn:sum").map_err(|e| if e.code == "XPTY0004" { XdmError::new("FORG0006", e.message) } else { e })?,
        });
    }
    Ok(total.map(|d| vec![Item::Atomic(AtomicValue::Duration(d))]).unwrap_or_default())
}

// ---- the function conversion rules ------------------------------------

/// Atomization (XPath 3.1 §2.4.2) of a whole sequence.
pub fn atomize<'d>(seq: Seq<'d>) -> XdmResult<Seq<'d>> {
    if seq.iter().all(|i| matches!(i, Item::Atomic(_))) {
        return Ok(seq);
    }
    let mut out = Vec::with_capacity(seq.len());
    for i in &seq {
        match i {
            // an array atomizes to its members' atomized values
            Item::Array(_) => {
                let mut flat = Vec::new();
                rt::flatten_into(std::slice::from_ref(i), &mut flat);
                out.extend(atomize(flat)?);
            }
            other => out.push(Item::Atomic(other.atomize()?)),
        }
    }
    Ok(out)
}

/// One argument through the conversion rules for EXPECTED: the kernel's
/// coercion of a sequence (xdm::rt::coerce::coerce_seq — atomization, the
/// untypedAtomic cast, numeric and URI promotion, 4.0's relabeling and
/// Implicit Casting, a node, map, array or function item's kind, the
/// cardinality: the one implementation the compiled tier's entries call
/// too, plan-0134 S2), and for a typed map, array or function type what
/// the kernel cannot judge: the typed match, and 4.0's refusal of a
/// substantively disjoint function before the body calls it (plan-0099 S4).
pub fn convert<'d>(seq: Seq<'d>, expected: &SequenceType, position: usize, d: &crate::ctx::Dyn<'d>) -> XdmResult<Seq<'d>> {
    let xp40 = d.xp40.get();
    let seq = rt::coerce::coerce_seq(seq, expected, position, xp40)?;
    let bad = |what: String| XdmError::new("XPTY0004", format!("argument {}: {what}", position + 1));
    match expected.item {
        ItemType::FunctionTyped { params, .. } => {
            // function coercion's arity rule, at the boundary: 3.1 `If F and
            // the expected type have different arity, a type error is raised
            // [err:XPTY0004]' (§3.1.5.3); 4.0 `If F has higher arity than T'
            // (spec:xpath-40#id-function-coercion “Function Coercion”) — so a partial application refuses it when it is made
            for i in &seq {
                if let Some(n) = crate::ctx::arity_of(i) {
                    if n > params.len() || (!xp40 && n != params.len()) {
                        return Err(bad(format!("a function of arity {n} where the function type has {}", params.len())));
                    }
                }
            }
            if let Some(crate::types::ItemT::Function(g)) = crate::types::from_generated(expected).item {
                for i in &seq {
                    crate::ctx::refuse_disjoint_function(i, &g, d).map_err(|e| bad(e.message))?;
                }
            }
        }
        ItemType::MapTyped { .. } | ItemType::ArrayTyped { .. } => {
            let t = crate::types::from_generated(expected);
            if let Some(i) = seq.iter().find(|i| !t.item.as_ref().is_some_and(|it| it.matches(i))) {
                return Err(bad(format!("{} where {} is required", item_type_name(i), if matches!(expected.item, ItemType::MapTyped { .. }) { "a map" } else { "an array" })));
            }
        }
        _ => {}
    }
    Ok(seq)
}

fn item_type_name(i: &Item<'_>) -> String {
    match i {
        Item::Atomic(a) => a.type_name().to_string(),
        Item::Node(_) => "a node".into(),
        Item::Function(_) => "a function item".into(),
        Item::Map(_) => "a map".into(),
        Item::Array(_) => "an array".into(),
    }
}

/// An array position K relabeled as an xs:integer under 4.0 (XP40), where
/// the lookup and an array called as a function are array:get's
/// (xpath-40@2026-10-28#id-postfix-lookup: `data($K) ! array:get($V, .)'),
/// whose xs:integer parameter relabels the xs:decimal 1.0 ([`relabel`];
/// QT4 Lookup-118a, cl's RELABELED-INTEGER); K itself otherwise.
pub fn relabel_position<'d>(k: Item<'d>, xp40: bool) -> Item<'d> {
    match &k {
        Item::Atomic(a) if xp40 => relabel(a, "integer").map(Item::Atomic).unwrap_or(k),
        _ => k,
    }
}

// ---- operators ---------------------------------------------------------

/// SEQ with every derived integer read as the xs:integer it is (XPath 3.1
/// §B.1): what the kernel's operators and functions take. A sequence
/// with none is returned as it is.
pub fn prim<'d>(seq: Seq<'d>) -> Seq<'d> {
    if !seq.iter().any(|i| matches!(i, Item::Atomic(AtomicValue::DerivedInteger(..)))) {
        return seq;
    }
    seq.into_iter()
        .map(|i| match i {
            Item::Atomic(a) => Item::Atomic(a.primitive()),
            other => other,
        })
        .collect()
}

fn prim_ref<'a, 'd>(s: &'a [Item<'d>]) -> std::borrow::Cow<'a, [Item<'d>]> {
    if s.iter().any(|i| matches!(i, Item::Atomic(AtomicValue::DerivedInteger(..)))) {
        std::borrow::Cow::Owned(prim(s.to_vec()))
    } else {
        std::borrow::Cow::Borrowed(s)
    }
}

/// An operand atomized (arrays flattened) and read as primitive values.
fn operand<'a, 'd>(s: &'a [Item<'d>]) -> XdmResult<std::borrow::Cow<'a, [Item<'d>]>> {
    if s.iter().any(|i| matches!(i, Item::Array(_) | Item::Map(_))) {
        return Ok(std::borrow::Cow::Owned(prim(atomize(s.to_vec())?)));
    }
    Ok(prim_ref(s))
}

pub fn arith<'d>(a: &[Item<'d>], b: &[Item<'d>], op: Arith) -> XdmResult<Seq<'d>> {
    rt::arith(&operand(a)?, &operand(b)?, op, false)
}

pub fn unary<'d>(a: &[Item<'d>], negate: bool) -> XdmResult<Seq<'d>> {
    rt::unary(&prim_ref(a), negate, false)
}

pub fn general_compare(a: &[Item<'_>], b: &[Item<'_>], op: Cmp) -> XdmResult<bool> {
    rt::general_compare(&operand(a)?, &operand(b)?, op, &STATIC_NS)
}

/// [`general_compare`] in the statically known namespaces NS: an
/// untypedAtomic compared with an xs:QName is cast in them (XPath 3.1
/// §3.7.2, the prolog's and the environment's prefixes).
pub fn general_compare_in(a: &[Item<'_>], b: &[Item<'_>], op: Cmp, ns: &rt::StaticNs<'_>) -> XdmResult<bool> {
    rt::general_compare(&operand(a)?, &operand(b)?, op, ns)
}

pub fn value_compare<'d>(a: &[Item<'d>], b: &[Item<'d>], op: Cmp) -> XdmResult<Seq<'d>> {
    rt::value_compare(&operand(a)?, &operand(b)?, op)
}

/// The default collation in force for a comparison (XPath 3.1 §3.7.1,
/// §3.7.2, and §2.1.1's default collation, `the collation to be used by
/// functions and operators for comparing and ordering values of type
/// xs:string and xs:anyURI'; XQuery's default collation declaration, XSLT
/// 3.0 §3.7.1's [xsl:]default-collation): None for the
/// codepoint collation, for none declared, and — as before cl plan-0666 —
/// for a URI this kernel does not recognise.
pub fn comparison_collation(cx: &Cx<'_, '_>) -> Option<Collation> {
    let d = cx.dynx().default_collation.borrow();
    let uri = d.as_deref().filter(|u| *u != CODEPOINT)?;
    xdm::collation::parse_uri(uri).ok().flatten()
}

/// [`general_compare_gen`] with two strings compared in COLL (cl
/// plan-0666; [`comparison_collation`]).
pub fn general_compare_gen_in(a: &[Item<'_>], b: &[Item<'_>], op: Cmp, ns: &rt::StaticNs<'_>, xp40: bool, coll: Option<&Collation>) -> XdmResult<bool> {
    let Some(c) = coll else { return general_compare_gen(a, b, op, ns, xp40) };
    if xp40 {
        rt::general_compare_40_in(&operand(a)?, &operand(b)?, op, ns, Some(c))
    } else {
        rt::general_compare_in(&operand(a)?, &operand(b)?, op, ns, Some(c))
    }
}

/// A general comparison in XPath 1.0 compatibility mode (XPath 3.1 §3.7.2;
/// rt::general_compare_bc), two strings in COLL (cl plan-0666).
pub fn general_compare_bc(a: &[Item<'_>], b: &[Item<'_>], op: Cmp, ns: &rt::StaticNs<'_>, coll: Option<&Collation>) -> XdmResult<bool> {
    rt::general_compare_bc_in(&operand(a)?, &operand(b)?, op, ns, coll)
}

/// [`value_compare_gen`] with two strings compared in COLL (cl plan-0666).
pub fn value_compare_gen_in<'d>(a: &[Item<'d>], b: &[Item<'d>], op: Cmp, xp40: bool, coll: Option<&Collation>) -> XdmResult<Seq<'d>> {
    let Some(c) = coll else { return value_compare_gen(a, b, op, xp40) };
    if xp40 {
        rt::value_compare_40_in(&operand(a)?, &operand(b)?, op, Some(c))
    } else {
        rt::value_compare_in(&operand(a)?, &operand(b)?, op, Some(c))
    }
}

/// [`general_compare_in`] under the generation XP40 names (Dyn::xp40):
/// XPath 4.0's two comparison rules (rt::general_compare_40 — a decimal
/// against a float or double exactly, an untypedAtomic against a numeric
/// cast to its primitive type) when it is set, 3.1's otherwise (cl
/// plan-0341, decision 549).
pub fn general_compare_gen(a: &[Item<'_>], b: &[Item<'_>], op: Cmp, ns: &rt::StaticNs<'_>, xp40: bool) -> XdmResult<bool> {
    if xp40 {
        rt::general_compare_40(&operand(a)?, &operand(b)?, op, ns)
    } else {
        general_compare_in(a, b, op, ns)
    }
}

/// [`value_compare`] under the generation XP40 names: 4.0's exact
/// comparison (rt::value_compare_40) when it is set (cl plan-0341).
pub fn value_compare_gen<'d>(a: &[Item<'d>], b: &[Item<'d>], op: Cmp, xp40: bool) -> XdmResult<Seq<'d>> {
    if xp40 {
        rt::value_compare_40(&operand(a)?, &operand(b)?, op)
    } else {
        value_compare(a, b, op)
    }
}

pub fn ebv(seq: &[Item<'_>]) -> XdmResult<bool> {
    rt::ebv(seq)
}

/// The longest range the kernel materializes: its sequences are vectors,
/// and `1 to 4000000000` is not a vector this side can hold.
pub const RANGE_LIMIT: i64 = 10_000_000;

/// `V op (FROM to TO)` (RANGE_LEFT false) or `(FROM to TO) op V`
/// decided by the range's bounds, or None when it is not that case — V
/// one xs:integer, FROM and TO one xs:integer each, FROM <= TO. The CL
/// engine's %INTEGER-VS-BOUNDS: = is membership, != fails only for a
/// one-member range equal to V, < and <= test the top, > and >= the
/// bottom; a range on the left mirrors the operator.
pub fn range_compare(value: &[Item<'_>], from: &[Item<'_>], to: &[Item<'_>], op: Cmp, range_left: bool) -> Option<bool> {
    let int = |s: &[Item<'_>]| match s {
        [Item::Atomic(AtomicValue::Integer(i) | AtomicValue::DerivedInteger(i, _))] => Some(i.clone()),
        _ => None,
    };
    let (v, lo, hi) = (int(value)?, int(from)?, int(to)?);
    if lo > hi {
        return None;
    }
    let op = if range_left {
        match op {
            Cmp::Lt => Cmp::Gt,
            Cmp::Le => Cmp::Ge,
            Cmp::Gt => Cmp::Lt,
            Cmp::Ge => Cmp::Le,
            other => other,
        }
    } else {
        op
    };
    Some(match op {
        Cmp::Eq => lo <= v && v <= hi,
        Cmp::Ne => lo < hi || v != lo,
        Cmp::Lt => v < hi,
        Cmp::Le => v <= hi,
        Cmp::Gt => v > lo,
        Cmp::Ge => v >= lo,
    })
}

/// `A to B` (XPath 3.1 §3.4.1), the kernel's, behind the size guard.
pub fn range<'d>(a: &[Item<'d>], b: &[Item<'d>]) -> XdmResult<Seq<'d>> {
    let (a, b) = (&*prim_ref(a), &*prim_ref(b));
    if let ([Item::Atomic(AtomicValue::Integer(x))], [Item::Atomic(AtomicValue::Integer(y))]) = (a, b) {
        if y.sub(x) >= Int::from(RANGE_LIMIT) {
            return Err(crate::plan::limit_error("XPDY0130", "a range beyond the materialization limit"));
        }
    }
    rt::range(a, b, false)
}

/// `A || B` (XPath 3.1 §3.6): fn:concat of the two.
pub fn string_concat<'d>(a: Seq<'d>, b: Seq<'d>) -> XdmResult<Seq<'d>> {
    // the operands atomized first: a function item is FOTY0013 (op-concat-18)
    rt::fn_concat_body(&[atomize(a)?, atomize(b)?])
}

/// `E?K` (XPath 3.1 §3.11.3): each map's values for the keys, each
/// array's members at the positions; `*` every value or member. An item
/// that is neither is XPTY0004.
pub fn lookup<'d>(base: Seq<'d>, key: &LookupKey, cx: &Cx<'_, 'd>) -> XdmResult<Seq<'d>> {
    let keys = match key {
        LookupKey::Wildcard => None,
        LookupKey::Expr(e) => Some(prim(atomize(e.eval(cx)?)?)),
    };
    let mut out = Vec::new();
    for item in &base {
        match (item, &keys) {
            (Item::Map(m), None) => m.entries.iter().for_each(|(_, v)| out.extend(v.iter().cloned())),
            (Item::Map(m), Some(ks)) => {
                for k in ks {
                    let Item::Atomic(k) = k else { unreachable!("atomized") };
                    if let Some(v) = m.get(k) {
                        out.extend(v.iter().cloned());
                    }
                }
            }
            (Item::Array(a), None) => a.iter().for_each(|m| out.extend(m.iter().cloned())),
            (Item::Array(a), Some(ks)) => {
                for k in ks {
                    // an untypedAtomic key is cast to xs:integer (the CL
                    // engine's reading, QT3 Lookup-021)
                    let k = match k {
                        Item::Atomic(AtomicValue::UntypedAtomic(_)) => match k {
                            Item::Atomic(a) => Item::Atomic(cast_atomic(a.clone(), "integer")?),
                            _ => unreachable!(),
                        },
                        other => other.clone(),
                    };
                    let k = relabel_position(k, cx.dynx().xp40.get());
                    let i = rt::array_index(std::slice::from_ref(&k), a.len(), "a lookup")?;
                    out.extend(a[i].iter().cloned());
                }
            }
            _ => return Err(XdmError::new("XPTY0004", "a lookup's left side is not a map or an array")),
        }
    }
    Ok(out)
}

/// `map { K: V, … }` (XPath 3.1 §3.11.1.1): each key one atomic value
/// (XPTY0004 otherwise), no two the same key (CODE: XQDY0137, or XSLT 3.0
/// §21.4's XTDE3365 in a 3.0 stylesheet — the plan's choice, cl plan-0628).
/// `map { … }`: each entry in order into one map. A keyless entry (XPath
/// 4.0 spec:xpath-40#id-map-constructors “Map Constructors”, the engine's EVAL-MAP-CONSTRUCTOR; cl plan-0341) puts
/// every entry of each map its value delivers — `Each item in the sequence
/// must be a map' (XPTY0004; this port has no JNode) — so the result is
/// the merge in order, and a key met twice, keyed or not, is XQDY0137.
pub fn map_ctor<'d>(entries: &[(Option<Expr>, Expr)], code: &str, cx: &Cx<'_, 'd>) -> XdmResult<Seq<'d>> {
    let mut m = rt::XMap::default();
    let put = |m: &mut rt::XMap<'d>, key: AtomicValue, value: Seq<'d>| {
        if m.get(&key).is_some() {
            return Err(XdmError::new(code, format!("the key {} appears twice in a map constructor", key.string_value())));
        }
        m.entries.push((key, value));
        Ok(())
    };
    for (k, v) in entries {
        let Some(k) = k else {
            for item in v.eval(cx)? {
                let Item::Map(component) = item else {
                    return Err(XdmError::new("XPTY0004", "a map constructor entry with no key delivers an item that is not a map"));
                };
                for (key, value) in &component.entries {
                    put(&mut m, key.clone(), value.clone())?;
                }
            }
            continue;
        };
        let key = match prim(atomize(k.eval(cx)?)?).as_slice() {
            [Item::Atomic(a)] => a.clone(),
            _ => return Err(XdmError::new("XPTY0004", "a map constructor's key is not one atomic value")),
        };
        put(&mut m, key, v.eval(cx)?)?;
    }
    Ok(vec![rt::map_item(m)])
}

// ---- casts -------------------------------------------------------------
/// The built-in list types (XSD 1.1 Part 2 §3.4.5, §3.4.10, §3.4.12) and
/// the type of their items.
pub const LIST_TYPES: &[(&str, StrType)] = &[("NMTOKENS", StrType::NmToken), ("IDREFS", StrType::IdRef), ("ENTITIES", StrType::Entity)];

/// Can the kernel cast to T? A target it cannot reach is not yet covered.
pub fn check_cast_target(t: &'static str) -> Result<(), CompileError> {
    if t == "QName" || t == "numeric" || t == "error" || t == "dateTimeStamp" || as_item(t).is_some() || IntType::from_local(t).is_some() || LIST_TYPES.iter().any(|(l, _)| *l == t) {
        Ok(())
    } else {
        Err(CompileError::not_yet("type rule", format!("cast to xs:{t}")))
    }
}

/// `E cast as T?` (XPath 3.1 §3.14.2).
pub fn cast_expr<'d>(seq: Seq<'d>, t: &str, optional: bool, ns: &rt::StaticNs<'_>) -> XdmResult<Seq<'d>> {
    let atoms = atomize(seq)?;
    if let Some((l, item)) = LIST_TYPES.iter().find(|(l, _)| *l == t) {
        if atoms.is_empty() && !optional {
            return Err(XdmError::new("XPTY0004", format!("cast as xs:{t}: the empty sequence where one value is required")));
        }
        return rt::cast_list(atoms, *item, &format!("xs:{l}"));
    }
    match atoms.len() {
        0 if optional => Ok(Vec::new()),
        0 => Err(XdmError::new("XPTY0004", format!("cast as xs:{t}: the empty sequence where one value is required"))),
        1 => {
            let Some(Item::Atomic(a)) = atoms.into_iter().next() else { unreachable!() };
            Ok(vec![Item::Atomic(cast_atomic_ns(a, t, ns)?)])
        }
        n => Err(XdmError::new("XPTY0004", format!("cast as xs:{t}: {n} items where one is required"))),
    }
}

/// `E castable as T?`: whether the cast would succeed. An error the cast
/// raises is false; a value the kernel cannot represent stays not-yet.
pub fn castable<'d>(seq: Seq<'d>, t: &str, optional: bool, ns: &rt::StaticNs<'_>) -> XdmResult<Seq<'d>> {
    match cast_expr(seq, t, optional, ns) {
        Ok(_) => Ok(rt::boolean(true)),
        Err(e) if e.code == crate::plan::NOT_YET || e.message.contains(crate::plan::KERNEL_LIMIT) => Err(e),
        Err(_) => Ok(rt::boolean(false)),
    }
}

// ---- bodies ------------------------------------------------------------

pub const HTML_ASCII: &str = "http://www.w3.org/2005/xpath-functions/collation/html-ascii-case-insensitive";

/// The string of an `xs:string?` argument, "" for the empty sequence.
fn opt_string(seq: &[Item<'_>]) -> XdmResult<String> {
    match seq {
        [] => Ok(String::new()),
        [one] => one.string_value(),
        _ => Err(XdmError::new("XPTY0004", "a string argument of more than one item")),
    }
}

/// The substring functions under the HTML ASCII case-insensitive collation
/// (F&O 3.1 §5.3.5): A to Z read as a to z, every other character as
/// itself; a match's position is the same in the original, since ASCII
/// case mapping keeps lengths.
fn html_ascii_substring<'d>(b: F, s: &[Item<'_>], t: &[Item<'_>]) -> XdmResult<Seq<'d>> {
    let (orig, needle) = (opt_string(s)?, opt_string(t)?);
    let (hay, pin) = (orig.to_ascii_lowercase(), needle.to_ascii_lowercase());
    Ok(match b {
        F::Contains => rt::boolean(hay.contains(&pin)),
        F::StartsWith => rt::boolean(hay.starts_with(&pin)),
        F::EndsWith => rt::boolean(hay.ends_with(&pin)),
        F::SubstringBefore => rt::string(hay.find(&pin).map(|i| &orig[..i]).unwrap_or("")),
        _ => rt::string(hay.find(&pin).map(|i| &orig[i + pin.len()..]).unwrap_or("")),
    })
}

/// The collation argument SEQ names (the default collation when there is
/// none), None for the codepoint collation: a relative URI resolved
/// against the static base URI, FOCH0002 without one or for a collation
/// not provided. For a function that matches SUBSTRINGS (UNITS), a UCA
/// collation with numeric=yes is FOCH0004: F&O 3.1 §5.3.4 — such a
/// collation has no collation units (fn-contains-32 and its kin).
pub fn resolve_collation(seq: Option<&[Item<'_>]>, units: bool, cx: &Cx<'_, '_>) -> XdmResult<Option<Collation>> {
    let uri = match seq {
        None => match cx.dynx().default_collation.borrow().clone() {
            Some(u) => u,
            None => return Ok(None),
        },
        // a collation parameter is xs:string, not xs:string?
        // (K-SeqIndexOfFunc-3: index-of((1, 2, 3), 1, ()))
        Some([]) => return Err(XdmError::new("XPTY0004", "a collation argument is the empty sequence")),
        Some([c]) => c.string_value()?,
        Some(_) => return Err(XdmError::new("XPTY0004", "a collation argument of more than one item")),
    };
    let uri = if crate::docs::has_scheme(&uri) {
        uri
    } else {
        match cx.dynx().base.borrow().as_deref() {
            Some(b) => rt::resolve_reference(&uri, b),
            None => return Err(XdmError::new("FOCH0002", format!("relative collation URI \"{uri}\" and no static base URI"))),
        }
    };
    if units {
        if let Some(q) = uri.strip_prefix("http://www.w3.org/2013/collation/UCA?") {
            if q.split(';').any(|p| p == "numeric=yes") {
                return Err(XdmError::new("FOCH0004", format!("collation {uri} does not support collation units")));
            }
        }
    }
    xdm::collation::parse_uri(&uri)
}

/// A and B in collation C's order (None the codepoint order).
pub fn collate(a: &str, b: &str, c: Option<&Collation>) -> std::cmp::Ordering {
    match c {
        None => a.cmp(b),
        Some(c) => xdm::collation::compare(a, b, c),
    }
}

/// Two nodes deep-equal (F&O 3.1 §14.2.1): the same kind and name; an
/// element's attributes the same set, its children the same after comments
/// and processing instructions are dropped; a document by its children; the
/// other kinds by their string value. The tree is untyped, so a value is
/// compared as the string it is.
pub fn nodes_deep_equal(p: xdm::NodeRef<'_>, q: xdm::NodeRef<'_>) -> XdmResult<bool> {
    nodes_deep_equal_in(p, q, None)
}

/// One pair's own comparison, before its children's.
enum PairDeep<'d> {
    Differs,
    Same,
    /// The same so far, if these children are, pair by pair.
    Children(Vec<xdm::NodeRef<'d>>, Vec<xdm::NodeRef<'d>>),
}

/// [`nodes_deep_equal`], string values compared under collation C (F&O
/// 3.1 §14.2.1: the collation applies to the nodes' text and attribute
/// values too). Each node pair visited reads the deadline, and a
/// collation's comparison is the metered one, reading it as its weights
/// are made (cl plan-0474, decision 763: one pair of large nodes was one
/// unit to fn:deep-equal's read, its recursion and its comparisons
/// unread).
#[inline(never)]
pub fn nodes_deep_equal_in(p: xdm::NodeRef<'_>, q: xdm::NodeRef<'_>, c: Option<&Collation>) -> XdmResult<bool> {
    // the pairs still to compare on the kernel's worklist, not the stack
    // (cl plan-0637: the recursion died at 13,727 nested elements
    // natively), in the recursion's order, the first that differs ending
    // the walk
    let mut pending: xdm::pending::Pending<(Vec<xdm::NodeRef<'_>>, Vec<xdm::NodeRef<'_>>, usize)> = xdm::pending::Pending::new();
    let mut next = Some((p, q));
    loop {
        if let Some((p, q)) = next.take() {
            match pair_deep_equal(p, q, c)? {
                PairDeep::Differs => return Ok(false),
                PairDeep::Same => {}
                PairDeep::Children(x, y) => pending.push((x, y, 0)),
            }
        }
        let Some(top) = pending.top() else { return Ok(true) };
        match (top.0.get(top.2).copied(), top.1.get(top.2).copied()) {
            (Some(m), Some(n)) => {
                top.2 += 1;
                next = Some((m, n));
            }
            _ => {
                pending.pop();
            }
        }
    }
}

fn pair_deep_equal<'d>(p: xdm::NodeRef<'d>, q: xdm::NodeRef<'d>, c: Option<&Collation>) -> XdmResult<PairDeep<'d>> {
    use xdm::NodeKind as K;
    xdm::metered::due_running(1, "fn:deep-equal")?;
    let same = |a: &str, b: &str| -> XdmResult<bool> {
        Ok(match c {
            Some(c) => xdm::collation::compare_metered(a, b, c)?.is_eq(),
            None => a == b,
        })
    };
    if p.kind() != q.kind() {
        return Ok(PairDeep::Differs);
    }
    let name = |n: xdm::NodeRef<'_>| n.name().map(|q| (q.namespace.as_deref().unwrap_or("").to_string(), q.local.to_string()));
    fn content(n: xdm::NodeRef<'_>) -> Vec<xdm::NodeRef<'_>> {
        n.children().filter(|c| matches!(c.kind(), xdm::NodeKind::Element | xdm::NodeKind::Text)).collect()
    }
    let children = |a: xdm::NodeRef<'d>, b: xdm::NodeRef<'d>| -> PairDeep<'d> {
        let (x, y) = (content(a), content(b));
        if x.len() != y.len() {
            return PairDeep::Differs;
        }
        PairDeep::Children(x, y)
    };
    let same_if = |b: bool| if b { PairDeep::Same } else { PairDeep::Differs };
    Ok(match p.kind() {
        K::Document => children(p, q),
        K::Element => {
            if name(p) != name(q) {
                return Ok(PairDeep::Differs);
            }
            let (pa, qa): (Vec<_>, Vec<_>) = (p.attributes().collect(), q.attributes().collect());
            if pa.len() != qa.len() {
                return Ok(PairDeep::Differs);
            }
            for a in &pa {
                let mut found = false;
                for b in &qa {
                    if name(*a) == name(*b) && same(&a.string_value(), &b.string_value())? {
                        found = true;
                        break;
                    }
                }
                if !found {
                    return Ok(PairDeep::Differs);
                }
            }
            children(p, q)
        }
        K::Attribute | K::ProcessingInstruction | K::Namespace => same_if(name(p) == name(q) && same(&p.string_value(), &q.string_value())?),
        K::Text | K::Comment => same_if(same(&p.string_value(), &q.string_value())?),
    })
}

/// fn:deep-equal over atomic values and nodes (F&O 3.1 §14.2.3).
pub fn deep_equal(a: &[Item<'_>], b: &[Item<'_>]) -> XdmResult<bool> {
    deep_equal_in(a, b, None)
}

/// fn:deep-equal, strings compared under collation C (None the codepoint
/// collation).
pub fn deep_equal_in(a: &[Item<'_>], b: &[Item<'_>], c: Option<&Collation>) -> XdmResult<bool> {
    if a.len() != b.len() {
        return Ok(false);
    }
    for (x, y) in a.iter().zip(b) {
        // each pair against the deadline (cl plan-0469, decision 752)
        xdm::metered::due_running(1, "fn:deep-equal")?;
        let same = match (x, y) {
            (Item::Atomic(p), Item::Atomic(q)) => {
                // NaN is NaN to deep-equal, a float's as a double's; a
                // derived integer is the integer it is
                let nan = |v: &AtomicValue| matches!(v, AtomicValue::Double(d) if d.is_nan()) || matches!(v, AtomicValue::Float(f) if f.is_nan());
                let text = |v: &AtomicValue| matches!(v, AtomicValue::String(..) | AtomicValue::AnyUri(_) | AtomicValue::UntypedAtomic(_));
                if nan(p) && nan(q) {
                    true
                } else if c.is_some() && text(p) && text(q) {
                    // a collation's comparison weighs its characters (cl plan-0469)
                    let (sx, sy) = (x.string_value()?, y.string_value()?);
                    xdm::metered::due_running(sx.len() + sy.len(), "fn:deep-equal")?;
                    collate(&sx, &sy, c).is_eq()
                } else {
                    rt::value_compare(&[Item::Atomic(p.clone().primitive())], &[Item::Atomic(q.clone().primitive())], Cmp::Eq)
                        .ok()
                        .and_then(|r| r.first().map(|i| matches!(i, Item::Atomic(AtomicValue::Boolean(true)))))
                        .unwrap_or(false)
                }
            }
            (Item::Node(p), Item::Node(q)) => nodes_deep_equal_in(*p, *q, c)?,
            (Item::Map(p), Item::Map(q)) => {
                p.entries.len() == q.entries.len()
                    && p.entries.iter().try_fold(true, |acc, (k, v)| -> XdmResult<bool> {
                        Ok(acc && match q.get(k) {
                            Some(w) => deep_equal_in(v, w, c)?,
                            None => false,
                        })
                    })?
            }
            (Item::Array(p), Item::Array(q)) => {
                p.len() == q.len() && p.iter().zip(q.iter()).try_fold(true, |acc, (x, y)| -> XdmResult<bool> { Ok(acc && deep_equal_in(x, y, c)?) })?
            }
            (Item::Function(_), _) | (_, Item::Function(_)) => {
                return Err(XdmError::new("FOTY0015", "fn:deep-equal: a function item"))
            }
            _ => false,
        };
        if !same {
            return Ok(false);
        }
    }
    Ok(true)
}

/// fn:type-of's string for one item (F&O 4.0 fn:type-of): a node's kind
/// test, `map(*)', `array(*)', `fn(*)', or an atomic value's type name —
/// `xs:NCName' as XSD spells it, where the engine's XT:XPATH-TYPE-NAME
/// writes `xs:ncname' (cl plan-0356 S1).
fn item_type_string(i: &Item<'_>) -> &'static str {
    use xdm::NodeKind as K;
    match i {
        Item::Node(n) => match n.kind() {
            K::Document => "document-node()",
            K::Element => "element()",
            K::Attribute => "attribute()",
            K::Text => "text()",
            K::Comment => "comment()",
            K::ProcessingInstruction => "processing-instruction()",
            K::Namespace => "namespace-node()",
        },
        Item::Map(_) => "map(*)",
        Item::Array(_) => "array(*)",
        Item::Function(_) => "fn(*)",
        Item::Atomic(a) => a.type_name(),
    }
}

fn context_arg<'d>(cx: &Cx<'_, 'd>, what: &str) -> XdmResult<Seq<'d>> {
    let _ = what;
    cx.focus.context()
}

/// fn:distinct-values' classes over VALUES under collation C, the walk of
/// the engine's MAP-DISTINCT-VALUE-CLASSES: each value with the number of
/// earlier values equal to it. Values are first bucketed by what equal
/// values share ([`rt::distinct_key`], a string by C's key) so 50,000
/// values are not compared pairwise (QT4 duplicate-values-509); within a
/// bucket, fn:distinct-values' equality under 4.0 (strings by the
/// collation, a decimal against a double exactly). Until cl plan-0474 a
/// value neither number nor string was bucketed by its TYPE NAME — finer
/// than the equality, which makes xs:duration('PT1S') and
/// xs:dayTimeDuration('PT1S') one value — and every date of a kind shared
/// one bucket. Under 4.0 fn:distinct-values walks it too (cl plan-0505),
/// WHAT the function the deadline names.
fn distinct_classes(values: &[Item<'_>], c: Option<&Collation>, what: &str) -> XdmResult<Vec<(AtomicValue, usize)>> {
    let string_like = |v: &AtomicValue| matches!(v, AtomicValue::String(..) | AtomicValue::UntypedAtomic(_) | AtomicValue::AnyUri(_));
    let bucket = |v: &AtomicValue| -> XdmResult<Vec<u8>> { Ok(rt::distinct_key(v, |s| xdm::collation::key_octets(s, c))) };
    let equal = |a: &AtomicValue, b: &AtomicValue| match c {
        Some(c) if string_like(a) && string_like(b) => xdm::collation::compare(&a.string_value(), &b.string_value(), c).is_eq(),
        _ => rt::distinct_equal_40(a, b),
    };
    let mut reps: std::collections::HashMap<Vec<u8>, Vec<(AtomicValue, usize)>> = std::collections::HashMap::new();
    let mut out = Vec::with_capacity(values.len());
    for item in values {
        // each value against the deadline, a collation's key weighing its
        // characters (cl plan-0469, decision 752)
        let Item::Atomic(v) = item else { return Err(XdmError::new("XPTY0004", "a value is not atomic")) };
        xdm::metered::due_running(if c.is_some() && string_like(v) { 1 + v.string_value().len() } else { 1 }, what)?;
        let members = reps.entry(bucket(v)?).or_default();
        let earlier = match members.iter_mut().find(|(r, _)| equal(r, v)) {
            Some((_, n)) => {
                *n += 1;
                *n - 1
            }
            None => {
                members.push((v.clone(), 1));
                0
            }
        };
        out.push((v.clone(), earlier));
    }
    Ok(out)
}

/// One of fn:slice's positional arguments: `xs:integer? := 0', so an
/// omitted argument and () are both 0 (the engine's %SLICE-INTEGER).
fn slice_integer(s: Option<&[Item<'_>]>) -> XdmResult<i64> {
    match s.map(|s| atomize(s.to_vec()).map(prim)).transpose()?.as_deref() {
        None | Some([]) => Ok(0),
        // clamped to half i64's range: a position or step beyond any
        // sequence's length selects as any other beyond it does, and the
        // negated step of a reversed slice cannot overflow (QT4 slice-196's
        // -9223372036854775808)
        Some([Item::Atomic(AtomicValue::Integer(i) | AtomicValue::DerivedInteger(i, _))]) => Ok(i.to_i64().unwrap_or(if i.is_negative() { i64::MIN } else { i64::MAX }).clamp(i64::MIN / 2, i64::MAX / 2)),
        _ => Err(XdmError::new("XPTY0004", "fn:slice: a position is not one xs:integer")),
    }
}

/// F&O 4.0 fn:slice's positional algebra, the engine's XPATH-SLICE: $S, $E
/// and $STEP resolved each on its own (0 the natural beginning or end, a
/// negative counted from the end, a 0 step +1 or -1 by direction), and a
/// negative step the same slice of the reversed sequence with all three
/// negated.
fn slice<T: Clone>(items: &[T], start: i64, end: i64, step: i64) -> Vec<T> {
    let n = items.len() as i64;
    if n == 0 {
        return Vec::new();
    }
    let s = if start == 0 && step < 0 { n } else if start == 0 { 1 } else if start < 0 { n + start + 1 } else { start };
    let e = if end == 0 && step < 0 { 1 } else if end == 0 { n } else if end < 0 { n + end + 1 } else { end };
    let st = if step == 0 { if e >= s { 1 } else { -1 } } else { step };
    if st < 0 {
        let rev: Vec<T> = items.iter().rev().cloned().collect();
        return slice(&rev, -s, -e, -st);
    }
    items.iter().enumerate().filter(|&(k, _)| {
        let pos = k as i64 + 1;
        pos >= s && pos <= e && (pos - s).rem_euclid(st) == 0
    }).map(|(_, i)| i.clone()).collect()
}

/// One item of a sequence: what a sequence costs per item.
pub const ITEM: usize = std::mem::size_of::<Item<'static>>();
/// One member of an array, or one sequence in a list of them, beside its
/// items.
const MEMBER: usize = std::mem::size_of::<Seq<'static>>();
/// One entry of a map, beside its value's items.
const ENTRY: usize = std::mem::size_of::<(AtomicValue, Seq<'static>)>();

/// The characters of an item's string value, counted without building it
/// where it is a string (a node's: its text, walked).
pub fn text_len(i: &Item<'_>) -> usize {
    match i {
        Item::Atomic(AtomicValue::String(s, _) | AtomicValue::UntypedAtomic(s) | AtomicValue::AnyUri(s)) => s.len(),
        Item::Atomic(a) => a.string_value().len(),
        Item::Node(n) => node_text_len(*n),
        _ => 0,
    }
}

fn node_text_len(n: xdm::NodeRef<'_>) -> usize {
    match n.kind() {
        xdm::NodeKind::Element | xdm::NodeKind::Document => n.children().map(node_text_len).sum(),
        _ => n.value().map_or(0, str::len),
    }
}

fn texts_len(s: &[Item<'_>]) -> usize {
    s.iter().map(text_len).sum()
}

/// An array's members, each with its own sequence: what a copy of it holds.
fn array_bytes(s: &[Item<'_>]) -> usize {
    s.iter()
        .map(|i| match i {
            Item::Array(a) => a.iter().map(|m| MEMBER + m.len() * ITEM).sum(),
            _ => 0,
        })
        .sum()
}

/// A map's entries, each with its value's items.
fn map_entry_bytes(s: &[Item<'_>]) -> usize {
    s.iter()
        .map(|i| match i {
            Item::Map(m) => m.entries.iter().map(|(_, v)| ENTRY + v.len() * ITEM).sum(),
            _ => 0,
        })
        .sum()
}

/// What a copy of a map holds: its entries and, past rt::INDEXED of them,
/// its index (cl plan-0615).
fn map_bytes(s: &[Item<'_>]) -> usize {
    map_entry_bytes(s) + s.iter().map(|i| if let Item::Map(m) = i { m.index_bytes() } else { 0 }).sum::<usize>()
}

/// The items an array flattens to.
fn flat_len(s: &[Item<'_>]) -> usize {
    s.iter()
        .map(|i| match i {
            Item::Array(a) => a.iter().map(|m| flat_len(m)).sum(),
            _ => 1,
        })
        .sum()
}

/// An upper bound on what fn:serialize writes for S: every character
/// escaped (`&quot;', six), every node's markup around its name, and an
/// indentation's line per node at its depth.
fn serial_bound(s: &[Item<'_>]) -> usize {
    fn node(n: xdm::NodeRef<'_>, depth: usize) -> usize {
        let name = n.name().map_or(0, |q| 2 * q.lexical().len());
        let mark = 16 + name + 2 * depth;
        mark + 6 * n.value().map_or(0, str::len) + n.attributes().map(|a| node(a, depth)).sum::<usize>() + n.children().map(|c| node(c, depth + 1)).sum::<usize>()
    }
    s.iter()
        .map(|i| match i {
            Item::Node(n) => node(*n, 0),
            Item::Atomic(_) => 1 + 6 * text_len(i),
            Item::Array(a) => 2 + a.iter().map(|m| 2 + serial_bound(m)).sum::<usize>(),
            Item::Map(m) => 2 + m.entries.iter().map(|(k, v)| 4 + 6 * k.string_value().len() + serial_bound(v)).sum::<usize>(),
            Item::Function(_) => 64,
        })
        .sum()
}

/// THE CENSUS IN CODE (cl plan-0458, decision 735; the record's
/// s1-census.txt): each builtin that builds a result in proportion to its
/// input in one call, by its name, and the bytes it is about to hold,
/// computed from its arguments before it runs — an amplifier's result
/// (A) or a copy's (B). The meter asks for them only while a ceiling is
/// held. fn:tokenize, fn:replace and fn:analyze-string ask again as they
/// find their matches; fn:random-number-generator's permute asks in
/// ctx.rs; the range, `||' and the curly array in eval.rs.
fn allocation(b: F, a: &[Seq<'_>]) -> Option<(&'static str, usize)> {
    use F::*;
    let arg = |i: usize| -> &[Item<'_>] { a.get(i).map(|v| v.as_slice()).unwrap_or(&[]) };
    let n = arg(0).len();
    let text = texts_len(arg(0));
    let chars = || arg(0).iter().map(|i| i.string_value().map_or(0, |s| s.chars().count())).sum::<usize>();
    Some(match b {
        // A, the amplifiers
        Replicate => ("fn:replicate", n.saturating_mul(slice_integer(Some(arg(1))).unwrap_or(0).max(0) as usize).saturating_mul(ITEM)),
        StringJoin => {
            let sep = a.get(1).map_or(0, |s| texts_len(s));
            ("fn:string-join", 2 * text + n * MEMBER + sep.saturating_mul(n.saturating_sub(1)))
        }
        Characters => ("fn:characters", chars().saturating_mul(ITEM + 20)),
        Graphemes => ("fn:graphemes", chars().saturating_mul(ITEM + 20)),
        StringToCodepoints => ("fn:string-to-codepoints", chars().saturating_mul(ITEM)),
        Tokenize => ("fn:tokenize", text),
        Replace => ("fn:replace", text),
        AnalyzeString => ("fn:analyze-string", text),
        Serialize => ("fn:serialize", serial_bound(arg(0))),
        UpperCase => ("fn:upper-case", 3 * text),
        LowerCase => ("fn:lower-case", 3 * text),
        EncodeForUri => ("fn:encode-for-uri", 3 * text),
        IriToUri => ("fn:iri-to-uri", 3 * text),
        EscapeHtmlUri => ("fn:escape-html-uri", 3 * text),
        // B, the copies: a string's (its operand read, its result built)
        Concat => ("fn:concat", a.iter().map(|s| texts_len(s)).sum()),
        CodepointsToString => ("fn:codepoints-to-string", 4 * n),
        Translate => ("fn:translate", 2 * text),
        NormalizeSpace if !a.is_empty() => ("fn:normalize-space", 2 * text),
        Substring => ("fn:substring", 2 * text),
        SubstringBefore => ("fn:substring-before", 2 * text),
        SubstringAfter => ("fn:substring-after", 2 * text),
        SubstringBeforeLast => ("fn:substring-before-last", 2 * text),
        SubstringAfterLast => ("fn:substring-after-last", 2 * text),
        TrimSpace if !a.is_empty() => ("fn:trim-space", 2 * text),
        // a sequence's
        Reverse => ("fn:reverse", n * ITEM),
        Tail => ("fn:tail", n * ITEM),
        Subsequence => ("fn:subsequence", n * ITEM),
        Remove => ("fn:remove", n * ITEM),
        InsertBefore => ("fn:insert-before", (n + arg(2).len()) * ITEM),
        Slice => ("fn:slice", n * ITEM),
        ItemsAt => ("fn:items-at", 2 * arg(1).len() * ITEM),
        Sort => ("fn:sort", n * (3 * ITEM + MEMBER)),
        DistinctValues => ("fn:distinct-values", 2 * n * ITEM),
        DuplicateValues => ("fn:duplicate-values", 2 * n * ITEM),
        IndexOf => ("fn:index-of", n * ITEM),
        Data if !a.is_empty() => ("fn:data", n * ITEM),
        Unordered => ("fn:unordered", n * ITEM),
        Trace => ("fn:trace", n * ITEM),
        // a map's and an array's
        MapPut => ("map:put", map_bytes(arg(0)) + ENTRY + arg(2).len() * ITEM),
        MapRemove => ("map:remove", map_bytes(arg(0))),
        MapMerge => ("map:merge", map_bytes(arg(0))),
        MapKeys => ("map:keys", map_entry_bytes(arg(0)) / ENTRY.max(1) * ITEM),
        ArrayPut => ("array:put", array_bytes(arg(0)) + arg(2).len() * ITEM),
        ArrayAppend => ("array:append", array_bytes(arg(0)) + MEMBER + arg(1).len() * ITEM),
        ArrayTail => ("array:tail", array_bytes(arg(0))),
        ArrayReverse => ("array:reverse", array_bytes(arg(0))),
        ArraySubarray => ("array:subarray", array_bytes(arg(0))),
        ArrayRemove => ("array:remove", array_bytes(arg(0))),
        ArrayInsertBefore => ("array:insert-before", array_bytes(arg(0)) + MEMBER + arg(2).len() * ITEM),
        ArrayJoin => ("array:join", array_bytes(arg(0))),
        ArrayFlatten => ("array:flatten", flat_len(arg(0)) * ITEM),
        ArraySlice => ("array:slice", array_bytes(arg(0))),
        ArraySort => ("array:sort", 2 * array_bytes(arg(0)) + flat_len(arg(0)) * ITEM),
        _ => return None,
    })
}

pub fn body<'d>(b: F, a: &[Seq<'d>], cx: &Cx<'_, 'd>) -> XdmResult<Seq<'d>> {
    let f = cx;
    use F::*;
    let arg = |i: usize| -> &[Item<'d>] { a.get(i).map(|v| v.as_slice()).unwrap_or(&[]) };
    let opt = |i: usize| -> Option<&[Item<'d>]> { a.get(i).map(|v| v.as_slice()) };
    match b {
        True => Ok(rt::boolean(true)),
        False => Ok(rt::boolean(false)),
        Not => rt::fn_not(arg(0)),
        Boolean => rt::fn_boolean(arg(0)),
        Count => Ok(rt::fn_count(arg(0))),
        Empty => Ok(rt::fn_empty(arg(0))),
        Exists => Ok(rt::fn_exists(arg(0))),
        Reverse => Ok(rt::fn_reverse(arg(0))),
        Head => Ok(rt::fn_head(arg(0))),
        Tail => Ok(rt::fn_tail(arg(0))),
        // spec:fn-40#func-foot “fn:foot”: `the last item in a sequence'
        Foot => Ok(arg(0).last().cloned().into_iter().collect()),
        // spec:fn-40#func-identity “fn:identity”: `The function returns $input.'
        Identity => Ok(arg(0).to_vec()),
        // spec:fn-40#func-characters “fn:characters”: `Splits the supplied string into a
        // sequence of single-character strings', () and "" giving ()
        Characters => match arg(0) {
            [] => Ok(Vec::new()),
            // the deadline read every STRIDE characters (cl plan-0469)
            [s] => {
                let s = s.string_value()?;
                let mut out = Vec::new();
                for (k, c) in s.chars().enumerate() {
                    if k % xdm::metered::STRIDE == 0 {
                        xdm::metered::due_n(xdm::metered::STRIDE, "fn:characters")?;
                    }
                    out.push(Item::Atomic(AtomicValue::String(c.to_string().as_str().into(), StrType::Str)));
                }
                Ok(out)
            }
            _ => Err(XdmError::new("XPTY0004", "fn:characters takes at most one string")),
        },
        // spec:fn-40#func-is-NaN “fn:is-NaN”: `true if the argument is the xs:float or
        // xs:double value NaN', any other atomic value false
        // F&O 4.0 fn:graphemes: `Each string in the sequence contains
        // one or more characters that collectively constitute a single
        // extended grapheme cluster, as defined by [UAX #29]', () and ""
        // giving ()
        Graphemes => match arg(0) {
            [] => Ok(Vec::new()),
            [s] => {
                let s = s.string_value()?;
                let gs = xdm::graphemes::graphemes(&s)?;
                let mut out = Vec::with_capacity(gs.len());
                for (k, g) in gs.into_iter().enumerate() {
                    if k % xdm::metered::STRIDE == 0 {
                        xdm::metered::due_n(xdm::metered::STRIDE, "fn:graphemes")?;
                    }
                    out.push(Item::Atomic(AtomicValue::String(g.into(), StrType::Str)));
                }
                Ok(out)
            }
            _ => Err(XdmError::new("XPTY0004", "fn:graphemes takes at most one string")),
        },
        // F&O 4.0 fn:char: `Returns a string, generally containing a single
        // character or glyph, identified by name or codepoint' — the
        // engine's FN:|char|: a permitted code point (under 4.0 every
        // character of XML 1.1), one of the five backslash escapes, or an
        // HTML5 reference name; else FOCH0005
        Char => {
            let bad = |what: &str| XdmError::new("FOCH0005", format!("fn:char: {what} is not a permitted character or reference name"));
            let found = match arg(0) {
                [Item::Atomic(AtomicValue::Integer(i) | AtomicValue::DerivedInteger(i, _))] => {
                    let cp = i.to_i64().and_then(|n| u32::try_from(n).ok()).filter(|&n| crate::jsonfn::permitted_40(n)).and_then(char::from_u32);
                    cp.map(|c| c.to_string()).ok_or_else(|| bad(&i.to_string()))?
                }
                [Item::Atomic(AtomicValue::String(s, _) | AtomicValue::UntypedAtomic(s))] => match &**s {
                    "\\n" => "\n".to_string(),
                    "\\r" => "\r".to_string(),
                    "\\t" => "\t".to_string(),
                    "\\b" => "\u{8}".to_string(),
                    "\\f" => "\u{C}".to_string(),
                    name => match xdm::html5_references::HTML5_REFERENCES.binary_search_by(|(n, _)| n.as_bytes().cmp(name.as_bytes())) {
                        Ok(k) => xdm::html5_references::HTML5_REFERENCES[k].1.iter().filter_map(|&c| char::from_u32(c)).collect(),
                        Err(_) => return Err(bad(&format!("{name:?}"))),
                    },
                },
                _ => return Err(XdmError::new("XPTY0004", "fn:char: $value is (xs:string | xs:integer)")),
            };
            Ok(rt::string(&found))
        }
        // F&O 4.0 fn:items-at: `the items in $input at the positions in
        // $at', in $at's order, a position outside 1 to count ignored
        ItemsAt => {
            let input = arg(0);
            let mut out = Vec::new();
            for p in prim(atomize(arg(1).to_vec())?) {
                if let Item::Atomic(AtomicValue::Integer(i) | AtomicValue::DerivedInteger(i, _)) = p {
                    if let Some(k) = i.to_i64().filter(|&k| k >= 1 && k as usize <= input.len()) {
                        out.push(input[k as usize - 1].clone());
                    }
                }
            }
            Ok(out)
        }
        // F&O 4.0 fn:slice and array:slice (`array:members, slice,
        // array:of-members'): the engine's XPATH-SLICE
        Slice => Ok(slice(arg(0), slice_integer(opt(1))?, slice_integer(opt(2))?, slice_integer(opt(3))?)),
        ArraySlice => {
            let arr = rt::array_arg(arg(0), "array:slice")?;
            let (s, e, st) = (slice_integer(opt(1))?, slice_integer(opt(2))?, slice_integer(opt(3))?);
            Ok(vec![rt::array_item(slice(arr, s, e, st))])
        }
        // F&O 4.0 fn:replicate: $count copies of $input, nodes not copied;
        // $count is xs:nonNegativeInteger
        Replicate => {
            let n = slice_integer(Some(arg(1)))?;
            if n < 0 {
                return Err(XdmError::new("XPTY0004", "fn:replicate: $count is xs:nonNegativeInteger"));
            }
            Ok(arg(0).iter().cloned().cycle().take(arg(0).len() * n as usize).collect())
        }
        SubsequenceTest(which) => crate::hof::subsequence(which, arg(0), arg(1), opt(2), cx),
        // F&O 4.0 fn:all-equal `count(distinct-values($values, $collation))
        // le 1', fn:all-different `... eq count($values)', and
        // fn:duplicate-values `those items in $values that are contextually
        // equal to exactly one item appearing earlier' — the engine's three
        // over fn:distinct-values' classes
        // F&O 4.0 fn:substring-before-last and fn:substring-after-last:
        // before or after the last occurrence of $substring under the
        // collation (() the default); a zero-length $substring `occurs' at
        // the end, so before-last is $value and after-last ''; none, ''
        SubstringBeforeLast | SubstringAfterLast => {
            let before = b == SubstringBeforeLast;
            let (s, t) = (opt_string(arg(0))?, opt_string(arg(1))?);
            let c = resolve_collation(opt(2).filter(|s| !s.is_empty()), true, cx)?;
            if t.is_empty() {
                return Ok(rt::string(if before { &s } else { "" }));
            }
            let at = |hay: &str, pin: &str| hay.rfind(pin);
            let out = match c {
                None => at(&s, &t).map(|i| if before { s[..i].to_string() } else { s[i + t.len()..].to_string() }),
                Some(Collation::HtmlAscii) => at(&s.to_ascii_lowercase(), &t.to_ascii_lowercase()).map(|i| if before { s[..i].to_string() } else { s[i + t.len()..].to_string() }),
                Some(c) => {
                    let r = if before { xdm::collation::substring_before_last(&s, &t, &c)? } else { xdm::collation::substring_after_last(&s, &t, &c)? };
                    Some(r.ok_or_else(|| XdmError::new("FOCH0004", "a collation without collation units"))?)
                }
            };
            Ok(rt::string(&out.unwrap_or_default()))
        }
        // F&O 4.0 fn:trim-space: whitespace (U+0020, U+0009, U+000D,
        // U+000A) stripped from $value's start, end or both by the `side'
        // option; '' for (); an option the specification does not describe
        // XPTY0004 (the engine's %OPTIONS-MAP-40), a key that is no string
        // passed by
        TrimSpace => {
            let value = match opt(0) {
                Some(v) => atomize(v.to_vec())?,
                None => rt::fn_string_body(&context_arg(f, "fn:trim-space")?)?,
            };
            let s = opt_string(&value)?;
            let mut side = "both".to_string();
            match opt(1) {
                None | Some([]) => {}
                Some([Item::Map(m)]) => {
                    for (k, v) in &m.entries {
                        let AtomicValue::String(name, _) = k else { continue };
                        if &**name != "side" {
                            return Err(XdmError::new("XPTY0004", format!("fn:trim-space: the option \"{name}\" is not one the specification describes (side)")));
                        }
                        if !v.is_empty() {
                            side = opt_string(&atomize(v.clone())?)?;
                        }
                    }
                }
                Some(_) => return Err(XdmError::new("XPTY0004", "fn:trim-space: $options is map(*)?")),
            }
            let white = |c: char| matches!(c, ' ' | '\t' | '\r' | '\n');
            Ok(rt::string(match side.as_str() {
                "both" => s.trim_matches(white),
                "start" => s.trim_start_matches(white),
                "end" => s.trim_end_matches(white),
                _ => return Err(XdmError::new("XPTY0004", format!("fn:trim-space: side is enum('start', 'end', 'both'), got {side:?}"))),
            }))
        }
        AllEqual | AllDifferent | DuplicateValues => {
            // `$collation as xs:string? := fn:default-collation()': () is the
            // default, as an omitted argument is (the engine's
            // CALL-WITH-COLLATION)
            let c = resolve_collation(opt(1).filter(|s| !s.is_empty()), false, cx)?;
            let values = atomize(arg(0).to_vec())?;
            let classes = distinct_classes(&values, c.as_ref(), "fn:all-equal")?;
            Ok(match b {
                AllEqual => rt::boolean(classes.iter().filter(|(_, k)| *k == 0).count() <= 1),
                AllDifferent => rt::boolean(classes.iter().all(|(_, k)| *k == 0)),
                _ => classes.into_iter().filter(|(_, k)| *k == 1).map(|(v, _)| Item::Atomic(v)).collect(),
            })
        }
        // F&O 4.0 fn:atomic-equal: `under the rules used for comparing keys
        // in a map' (op:same-key), each argument exactly one atomic item
        AtomicEqual => match (prim(atomize(arg(0).to_vec())?).as_slice(), prim(atomize(arg(1).to_vec())?).as_slice()) {
            // xs:hexBinary and xs:base64Binary are one key space in 4.0 — the
            // same octets, the same key (the engine's SAME-KEY-P; QT4
            // atomic-equal-021a)
            ([Item::Atomic(AtomicValue::HexBinary(p) | AtomicValue::Base64Binary(p))], [Item::Atomic(AtomicValue::HexBinary(q) | AtomicValue::Base64Binary(q))]) => Ok(rt::boolean(p == q)),
            ([Item::Atomic(x)], [Item::Atomic(y)]) => Ok(rt::boolean(rt::same_key(x, y))),
            _ => Err(XdmError::new("XPTY0004", "fn:atomic-equal: an argument is not one atomic item")),
        },
        IsNaN => Ok(rt::boolean(matches!(arg(0), [Item::Atomic(AtomicValue::Double(x))] if x.is_nan()) || matches!(arg(0), [Item::Atomic(AtomicValue::Float(x))] if x.is_nan()))),
        Subsequence => rt::fn_subsequence_body(arg(0), arg(1), opt(2), false),
        Remove => rt::fn_remove_body(arg(0), arg(1)),
        InsertBefore => rt::fn_insert_before_body(arg(0), arg(1), arg(2)),
        // F&O 3.1 §14.2.2 fn:index-of: the collation applied to the
        // string-like values, 3.1's eq to every other (cl plan-0536,
        // decision 879), FOCH0002 only for a collation not supported
        IndexOf => {
            let c = resolve_collation(opt(2), false, cx)?;
            rt::fn_index_of_collated(arg(0), arg(1), c.as_ref())
        }
        // spec:fn-40#func-distinct-values “fn:distinct-values” under 4.0 (cl plan-0505,
        // decision 823): fn:duplicate-values' judgment — the collation
        // applied, a decimal against a double exactly, the two binary types
        // one — each class's first value kept; under 3.1, 3.1's eq and the
        // collation applied to the string-like values (F&O 3.1 §14.2.1
        // fn:distinct-values; cl plan-0536, decision 879)
        DistinctValues if cx.dynx().xp40.get() => {
            let c = resolve_collation(opt(1).filter(|s| !s.is_empty()), false, cx)?;
            let values = atomize(arg(0).to_vec())?;
            Ok(distinct_classes(&values, c.as_ref(), "fn:distinct-values")?.into_iter().filter(|(_, k)| *k == 0).map(|(v, _)| Item::Atomic(v)).collect())
        }
        DistinctValues => {
            let c = resolve_collation(opt(1), false, cx)?;
            rt::fn_distinct_values_collated(arg(0), c.as_ref())
        }
        ExactlyOne => match arg(0) {
            [_] => Ok(a[0].clone()),
            _ => Err(XdmError::new("FORG0005", "fn:exactly-one: not exactly one item")),
        },
        ZeroOrOne => match arg(0) {
            [] | [_] => Ok(a[0].clone()),
            _ => Err(XdmError::new("FORG0003", "fn:zero-or-one: more than one item")),
        },
        OneOrMore => match arg(0) {
            [] => Err(XdmError::new("FORG0004", "fn:one-or-more: the empty sequence")),
            _ => Ok(a[0].clone()),
        },
        Data => match opt(0) {
            Some(s) => atomize(s.to_vec()),
            None => atomize(context_arg(f, "fn:data")?),
        },
        String => match opt(0) {
            Some(s) => rt::fn_string_body(s),
            None => rt::fn_string_body(&context_arg(f, "fn:string")?),
        },
        StringLength => match opt(0) {
            Some(s) => rt::fn_string_length_body(s),
            None => rt::fn_string_length_body(&rt::fn_string_body(&context_arg(f, "fn:string-length")?)?),
        },
        Concat => rt::fn_concat_body(a),
        Contains | StartsWith | EndsWith | SubstringBefore | SubstringAfter => {
            match resolve_collation(opt(2), true, cx)? {
                None => {}
                Some(Collation::HtmlAscii) => return html_ascii_substring(b, arg(0), arg(1)),
                Some(c) => {
                    let (s, t) = (opt_string(arg(0))?, opt_string(arg(1))?);
                    let none = || XdmError::new("FOCH0004", "a collation without collation units");
                    return Ok(match b {
                        Contains => rt::boolean(xdm::collation::contains(&s, &t, &c)?.ok_or_else(none)?),
                        StartsWith => rt::boolean(xdm::collation::starts_with(&s, &t, &c)?.ok_or_else(none)?),
                        EndsWith => rt::boolean(xdm::collation::ends_with(&s, &t, &c)?.ok_or_else(none)?),
                        SubstringBefore => rt::string(&xdm::collation::substring_before(&s, &t, &c)?.ok_or_else(none)?),
                        _ => rt::string(&xdm::collation::substring_after(&s, &t, &c)?.ok_or_else(none)?),
                    });
                }
            }
            match b {
                Contains => rt::fn_contains_body(arg(0), arg(1), false),
                StartsWith => rt::fn_starts_with_body(arg(0), arg(1), false),
                EndsWith => rt::fn_ends_with_body(arg(0), arg(1), false),
                SubstringBefore => rt::fn_substring_before_body(arg(0), arg(1), false),
                _ => rt::fn_substring_after_body(arg(0), arg(1), false),
            }
        }
        Substring => rt::fn_substring_body(arg(0), arg(1), opt(2), false),
        UpperCase => rt::fn_upper_case_body(arg(0), false),
        LowerCase => rt::fn_lower_case_body(arg(0), false),
        NormalizeSpace => match opt(0) {
            Some(s) => rt::fn_normalize_space_body(s, false),
            None => rt::fn_normalize_space_body(&rt::fn_string_body(&context_arg(f, "fn:normalize-space")?)?, false),
        },
        Translate => rt::fn_translate_body(arg(0), arg(1), arg(2), false),
        StringJoin => rt::fn_string_join_body(arg(0), opt(1), false),
        // the XML version the case's dependency chose (plan-0021): 1.1's
        // Char admits the restricted characters
        // under 4.0 the repertoire is XML 1.1's whatever the binding (XDM 4.0
        // `XML and XSD Versions': `required to accept all characters allowed
        // by XML 1.1'; the engine's PERMITTED-UNDER-40-P; cl plan-0346 G3)
        CodepointsToString => rt::fn_codepoints_to_string_in(arg(0), cx.dynx().xml11.get() || cx.dynx().xp40.get()),
        StringToCodepoints => rt::fn_string_to_codepoints_body(arg(0)),
        Compare => {
            let c = resolve_collation(opt(2), false, cx)?;
            // F&O 4.0's fn:compare takes any atomic value (its row
            // xs:anyAtomicType?, where 3.1's xs:string? refused the rest):
            // a pair that is not two strings is ordered as fn:sort orders
            // its keys, NaN first, XPTY0004 where `lt' cannot compare them
            // (plan-0099 S3)
            let text = |s: &[Item<'d>]| s.iter().all(|i| matches!(i, Item::Atomic(AtomicValue::String(..) | AtomicValue::AnyUri(_) | AtomicValue::UntypedAtomic(_))));
            if cx.dynx().xp40.get() && !(text(arg(0)) && text(arg(1))) {
                return Ok(match (arg(0), arg(1)) {
                    ([], _) | (_, []) => Vec::new(),
                    ([x], [y]) => rt::integer(match crate::hof::key_cmp(std::slice::from_ref(x), std::slice::from_ref(y), c.as_ref())? {
                        std::cmp::Ordering::Less => -1,
                        std::cmp::Ordering::Equal => 0,
                        std::cmp::Ordering::Greater => 1,
                    }),
                    _ => return Err(XdmError::new("XPTY0004", "fn:compare: an argument of more than one item")),
                });
            }
            let one = |s: &[Item<'d>]| -> XdmResult<Option<std::string::String>> {
                match s {
                    [] => Ok(None),
                    [i] => Ok(Some(i.string_value()?)),
                    _ => Err(XdmError::new("XPTY0004", "fn:compare: an argument of more than one item")),
                }
            };
            Ok(match (one(arg(0))?, one(arg(1))?) {
                // metered: its keys asked for, the deadline read (cl plan-0469)
                (Some(x), Some(y)) => rt::integer(match c.as_ref() {
                    Some(c) => xdm::collation::compare_metered(&x, &y, c)?,
                    None => x.cmp(&y),
                } as i64),
                _ => Vec::new(),
            })
        }
        CodepointEqual => rt::fn_codepoint_equal(arg(0), arg(1)),
        Sum => {
            if arg(0).is_empty() {
                return Ok(match opt(1) {
                    Some(z) => z.to_vec(),
                    None => rt::integer(0),
                });
            }
            sum(arg(0))
        }
        Avg => {
            // an untypedAtomic is read as an xs:double, FORG0001 when it is
            // none (fn-avg-mix-args-066), not as NaN
            let read: Seq<'d> = arg(0)
                .iter()
                .map(|i| match i {
                    Item::Atomic(AtomicValue::UntypedAtomic(_)) => i.atomize().and_then(|a| cast_atomic(a, "double")).map(Item::Atomic),
                    other => Ok(other.clone()),
                })
                .collect::<XdmResult<_>>()?;
            let s = read.as_slice();
            if s.iter().any(|i| matches!(i, Item::Atomic(AtomicValue::Duration(_)))) {
                let total = sum(s)?;
                return rt::arith(&total, &rt::integer(s.len() as i64), Arith::Div, false);
            }
            rt::fn_avg_body(s)
        }
        Max | Min => {
            // strings ordered by the collation (F&O 3.1 §14.4.3, §14.4.4:
            // `using the collation'), the default one when none is given
            // (cl plan-0666; until then a collation other than the codepoint
            // one was FOCH0002 here)
            let c = resolve_collation(opt(1), false, cx)?;
            min_max(arg(0), b == Max, c.as_ref())
        }
        Abs => rt::fn_abs_body(arg(0)),
        Floor => rt::fn_floor_body(arg(0)),
        Ceiling => rt::fn_ceiling_body(arg(0)),
        Round => rt::fn_round_body(arg(0), opt(1)),
        RoundMode => rt::fn_round_mode_body(arg(0), opt(1), opt(2)),
        Binary(local) => crate::binary::call(local, a),
        RoundHalfToEven => rt::fn_round_half_to_even_body(arg(0), opt(1)),
        Number => match opt(0) {
            Some(s) => rt::fn_number_body(s, false),
            None => rt::fn_number_body(&context_arg(f, "fn:number")?, false),
        },
        Position => rt::fn_position(&cx.focus),
        Last => rt::fn_last(&cx.focus),
        Name => rt::fn_name_body(&opt(0).map(<[Item<'d>]>::to_vec).map_or_else(|| context_arg(f, "fn:name"), Ok)?),
        LocalName => rt::fn_local_name_body(&opt(0).map(<[Item<'d>]>::to_vec).map_or_else(|| context_arg(f, "fn:local-name"), Ok)?),
        // xs:anyURI, as F&O 3.1 §13.3 types it (the kernel answers a string)
        NamespaceUri => Ok(rt::fn_namespace_uri_body(&opt(0).map(<[Item<'d>]>::to_vec).map_or_else(|| context_arg(f, "fn:namespace-uri"), Ok)?)?
            .into_iter()
            .map(|i| Item::Atomic(AtomicValue::AnyUri(i.string_value().unwrap_or_default().into())))
            .collect()),
        Root => rt::fn_root_body(&opt(0).map(<[Item<'d>]>::to_vec).map_or_else(|| context_arg(f, "fn:root"), Ok)?),
        Error => match a.len() {
            0 => rt::fn_error_body(None, None),
            _ => {
                let r = rt::fn_error_body(opt(0), opt(1));
                if let (Some(v), Err(e)) = (opt(2), &r) {
                    *cx.dynx().error_value.borrow_mut() = Some((e.code.clone(), e.message.clone(), v.to_vec()));
                }
                r
            }
        },
        CurrentDateTime => Ok(rt::fn_current_datetime()),
        CurrentDate => Ok(rt::fn_current_date()),
        CurrentTime => Ok(rt::fn_current_time()),
        FunctionName => rt::function_name_body(arg(0)),
        FunctionArity => rt::function_arity_body(arg(0)),
        DeepEqual => {
            let c = resolve_collation(opt(2), false, cx)?;
            Ok(rt::boolean(deep_equal_in(arg(0), arg(1), c.as_ref())?))
        }
        DateComponent(kind, field) => rt::fn_date_component_body(arg(0), kind, field, "a date component function"),
        // a 4.0 static context reads its patterns by F&O 4.0's grammar (cl
        // plan-0666)
        Matches => xdm::regex::with_xpath40(cx.dynx().xp40.get(), || rt::fn_matches_body(arg(0), arg(1), opt(2), false)),
        Replace => xdm::regex::with_xpath40(cx.dynx().xp40.get(), || rt::fn_replace_body(arg(0), arg(1), arg(2), opt(3), false)),
        Tokenize => xdm::regex::with_xpath40(cx.dynx().xp40.get(), || rt::fn_tokenize_body(arg(0), opt(1), opt(2), false)),
        ImplicitTimezone => Ok(vec![Item::Atomic(AtomicValue::Duration(DurationValue::new(0, implicit_tz_minutes() as i128 * 60 * xdm::duration::NANOS, DurKind::DayTime)?))]),
        TimezoneFrom(kind) => Ok(match temporal_arg(arg(0), kind, "fn:timezone-from-*")? {
            Some(v) => match v.tz {
                Some(m) => vec![Item::Atomic(AtomicValue::Duration(DurationValue::new(0, m as i128 * 60 * xdm::duration::NANOS, DurKind::DayTime)?))],
                None => Vec::new(),
            },
            None => Vec::new(),
        }),
        AdjustToTimezone(kind) => {
            let Some(v) = temporal_arg(arg(0), kind, "fn:adjust-*-to-timezone")? else { return Ok(Vec::new()) };
            let tz = match opt(1) {
                None => Some(implicit_tz_minutes()),
                Some(s) => match duration_arg(s, "fn:adjust-*-to-timezone")? {
                    None => None,
                    Some(d) => Some(timezone_minutes(&d)?),
                },
            };
            Ok(vec![Item::Atomic(adjust(kind, v, tz)?)])
        }
        DurationComponent(field) => {
            let Some(d) = duration_arg(&atomize(arg(0).to_vec())?, "fn:*-from-duration")? else { return Ok(Vec::new()) };
            let (months, nanos) = (d.months, d.nanos);
            let secs = nanos / xdm::duration::NANOS;
            Ok(match field {
                DurField::Years => rt::integer(months / 12),
                DurField::Months => rt::integer(months % 12),
                DurField::Days => rt::integer((secs / 86_400) as i64),
                DurField::Hours => rt::integer(((secs % 86_400) / 3600) as i64),
                DurField::Minutes => rt::integer(((secs % 3600) / 60) as i64),
                DurField::Seconds => vec![Item::Atomic(AtomicValue::Decimal(DurationValue { months: 0, nanos: nanos % (60 * xdm::duration::NANOS), kind: DurKind::DayTime }.seconds_decimal()))],
            })
        }
        MapSize => Ok(rt::integer(rt::map_arg(arg(0), "map:size")?.entries.len() as i64)),
        MapKeys => Ok(rt::map_arg(arg(0), "map:keys")?.entries.iter().map(|(k, _)| Item::Atomic(k.clone())).collect()),
        MapContains => Ok(rt::boolean(rt::map_arg(arg(0), "map:contains")?.get(&rt::key_arg(arg(1), "map:contains")?.primitive()).is_some())),
        MapGet => Ok(rt::map_arg(arg(0), "map:get")?.get(&rt::key_arg(arg(1), "map:get")?.primitive()).cloned().unwrap_or_default()),
        MapPut => {
            let mut m = rt::map_arg(arg(0), "map:put")?.clone();
            m.put(rt::key_arg(arg(1), "map:put")?, a[2].clone());
            Ok(vec![rt::map_item(m)])
        }
        MapRemove => {
            let mut m = rt::map_arg(arg(0), "map:remove")?.clone();
            for k in arg(1) {
                m.remove(&k.atomize()?.primitive());
            }
            Ok(vec![rt::map_item(m)])
        }
        MapEntry => {
            let mut m = rt::XMap::default();
            m.put(rt::key_arg(arg(0), "map:entry")?, a[1].clone());
            Ok(vec![rt::map_item(m)])
        }
        MapMerge => {
            let dup = match opt(1) {
                None => rt::Duplicates::UseFirst,
                Some(o) => {
                    let o = rt::map_arg(o, "map:merge")?;
                    match o.get(&AtomicValue::string("duplicates")) {
                        None => rt::Duplicates::UseFirst,
                        Some(v) => match atomize(v.clone())?.as_slice() {
                            [Item::Atomic(AtomicValue::String(s, _) | AtomicValue::UntypedAtomic(s))] => match s.as_ref() {
                                "reject" => rt::Duplicates::Reject,
                                "use-first" => rt::Duplicates::UseFirst,
                                "use-last" => rt::Duplicates::UseLast,
                                "use-any" => rt::Duplicates::UseAny,
                                "combine" => rt::Duplicates::Combine,
                                other => return Err(XdmError::new("FOJS0005", format!("map:merge: duplicates \"{other}\""))),
                            },
                            _ => return Err(XdmError::new("XPTY0004", "map:merge: the duplicates option is not a string")),
                        },
                    }
                }
            };
            Ok(vec![rt::map_merge(arg(0), dup)?])
        }
        ArraySize => Ok(rt::integer(rt::array_arg(arg(0), "array:size")?.len() as i64)),
        ArrayGet => {
            let arr = rt::array_arg(arg(0), "array:get")?;
            Ok(arr[rt::array_index(arg(1), arr.len(), "array:get")?].clone())
        }
        ArrayPut => {
            let mut arr = rt::array_arg(arg(0), "array:put")?.clone();
            let i = rt::array_index(arg(1), arr.len(), "array:put")?;
            arr[i] = a[2].clone();
            Ok(vec![rt::array_item(arr)])
        }
        ArrayAppend => {
            let mut arr = rt::array_arg(arg(0), "array:append")?.clone();
            arr.push(a[1].clone());
            Ok(vec![rt::array_item(arr)])
        }
        ArrayHead => match rt::array_arg(arg(0), "array:head")?.first() {
            Some(m) => Ok(m.clone()),
            None => Err(XdmError::new("FOAY0001", "array:head of an empty array")),
        },
        ArrayTail => {
            let arr = rt::array_arg(arg(0), "array:tail")?;
            if arr.is_empty() {
                return Err(XdmError::new("FOAY0001", "array:tail of an empty array"));
            }
            Ok(vec![rt::array_item(arr[1..].to_vec())])
        }
        ArrayReverse => {
            let mut arr = rt::array_arg(arg(0), "array:reverse")?.clone();
            arr.reverse();
            Ok(vec![rt::array_item(arr)])
        }
        ArraySubarray => {
            let arr = rt::array_arg(arg(0), "array:subarray")?;
            let int = |s: &[Item<'_>], what: &str| -> XdmResult<i64> {
                match prim(atomize(s.to_vec())?).as_slice() {
                    // past i64: as i64's extreme, out of any array's bounds
                    [Item::Atomic(AtomicValue::Integer(i))] => Ok(i.to_i64().unwrap_or(if i.is_negative() { i64::MIN } else { i64::MAX })),
                    _ => Err(XdmError::new("XPTY0004", format!("array:subarray: {what} is not one xs:integer"))),
                }
            };
            let start = int(arg(1), "the start")?;
            // F&O 3.1 §17.3.8: a start outside 1 to size+1 is FOAY0001,
            // asked first (the two-argument form's computed length would
            // be negative for it)
            if start < 1 || start > arr.len() as i64 + 1 {
                return Err(XdmError::new("FOAY0001", "array:subarray: the start is outside the array"));
            }
            let len = match opt(2) {
                Some(l) => int(l, "the length")?,
                None => arr.len() as i64 - start + 1,
            };
            if len < 0 {
                return Err(XdmError::new("FOAY0002", "array:subarray: a negative length"));
            }
            if start < 1 || start > arr.len() as i64 + 1 || start + len > arr.len() as i64 + 1 {
                return Err(XdmError::new("FOAY0001", "array:subarray: outside the array"));
            }
            Ok(vec![rt::array_item(arr[(start - 1) as usize..(start - 1 + len) as usize].to_vec())])
        }
        ArrayRemove => {
            let arr = rt::array_arg(arg(0), "array:remove")?;
            let mut drop = Vec::new();
            for p in arg(1) {
                drop.push(rt::array_index(std::slice::from_ref(p), arr.len(), "array:remove")?);
            }
            Ok(vec![rt::array_item(arr.iter().enumerate().filter(|(i, _)| !drop.contains(i)).map(|(_, m)| m.clone()).collect())])
        }
        ArrayInsertBefore => {
            let mut arr = rt::array_arg(arg(0), "array:insert-before")?.clone();
            let i = rt::array_index(arg(1), arr.len() + 1, "array:insert-before")?;
            arr.insert(i, a[2].clone());
            Ok(vec![rt::array_item(arr)])
        }
        ArrayJoin => {
            let mut out = Vec::new();
            for i in arg(0) {
                match i {
                    Item::Array(m) => out.extend(m.iter().cloned()),
                    _ => return Err(XdmError::new("XPTY0004", "array:join: an item is not an array")),
                }
            }
            Ok(vec![rt::array_item(out)])
        }
        ArrayFlatten => {
            let mut out = Vec::new();
            rt::flatten_into(arg(0), &mut out);
            Ok(out)
        }
        FunctionLookup => function_lookup(arg(0), arg(1), cx),
        Innermost => crate::nodes::innermost(arg(0)),
        Outermost => crate::nodes::outermost(arg(0)),
        Lang | Id | ElementWithId | Idref => {
            let node = match opt(1) {
                Some(s) => match s {
                    [Item::Node(n)] => *n,
                    _ => return Err(XdmError::new("XPTY0004", "the node argument is not one node")),
                },
                None => cx.focus.node().map_err(|e| if e.code == "XPTY0020" { XdmError::new("XPTY0004", e.message) } else { e })?,
            };
            match b {
                Lang => crate::nodes::lang(arg(0), node),
                Id => crate::nodes::id(arg(0), node, "fn:id"),
                ElementWithId => crate::nodes::id(arg(0), node, "fn:element-with-id"),
                _ => crate::nodes::idref(arg(0), node),
            }
        }
        GenerateId | NodeName | HasChildren | Nilled | Path => {
            let v = match opt(0) {
                Some(s) => s.to_vec(),
                None => context_arg(cx, "a node function")?,
            };
            if let [i] = v.as_slice() {
                if i.as_node().is_none() {
                    return Err(XdmError::new(if opt(0).is_some() { "XPTY0004" } else { "XPTY0004" }, "a node function's argument is not a node"));
                }
            }
            match b {
                GenerateId => crate::nodes::generate_id(&v),
                NodeName => rt::fn_node_name_body(&v),
                HasChildren => rt::fn_has_children_body(&v),
                Nilled => rt::fn_nilled_body(&v),
                _ => rt::fn_path(&v),
            }
        }
        InScopePrefixes => crate::nodes::in_scope_prefixes(arg(0)),
        NamespaceUriForPrefix => crate::nodes::namespace_uri_for_prefix(arg(0), arg(1)),
        ResolveQName => crate::nodes::resolve_qname(arg(0), arg(1)),
        LocalNameFromQName => rt::fn_local_name_from_qname_body(arg(0)),
        // xs:anyURI, as F&O 3.1 §10.2.5 types it (the kernel answers a string)
        NamespaceUriFromQName => Ok(rt::fn_namespace_uri_from_qname_body(arg(0))?.into_iter().map(|i| Item::Atomic(AtomicValue::AnyUri(i.string_value().unwrap_or_default().into()))).collect()),
        PrefixFromQName => rt::fn_prefix_from_qname_body(arg(0)),
        DateTimeFn => rt::fn_datetime_body(arg(0), arg(1)),
        ParseXml | ParseXmlFragment => {
            let text = match arg(0) {
                [] => return Ok(Vec::new()),
                s => string_param(s, "fn:parse-xml: the text")?,
            };
            if b == ParseXml {
                crate::xmlfn::parse_xml(&text, cx)
            } else {
                crate::xmlfn::parse_xml_fragment(&text, cx)
            }
        }
        AnalyzeString => {
            let input = opt_string(arg(0))?;
            let pattern = string_param(arg(1), "fn:analyze-string: the pattern")?;
            let flags = match opt(2) {
                None => std::string::String::new(),
                Some(f) => string_param(f, "fn:analyze-string: the flags")?,
            };
            xdm::regex::with_xpath40(cx.dynx().xp40.get(), || crate::xmlfn::analyze_string(&input, &pattern, &flags, cx))
        }
        // F&O 3.1 §5.4.6 as the CL engine answers it: the form trimmed and
        // upper-cased; "" no normalization; NFC, NFD, NFKC, NFKD and
        // FULLY-NORMALIZED over Unicode 15.1.0; any other FOCH0003
        // F&O 3.1 §16.3.1 (plan-0034 S1)
        LoadXqueryModule => crate::xquery::load_xquery_module(arg(0), opt(1), cx.dynx()),
        // F&O 3.1 §16.3.2 through the host's processor (plan-0039 S2)
        Transform => match cx.dynx().transformer.get() {
            Some(t) => t.transform(arg(0), cx),
            None => Err(crate::plan::not_yet_error("missing function", "fn:transform#1")),
        },
        // the seed's state as cl's %RNG-SEED-STATE: an integer its own, any
        // other value cl's printed form hashed; absent or empty, the
        // current dateTime (plan-0127)
        RandomNumberGenerator => {
            let seed = match opt(0) {
                None | Some([]) => crate::ctx::rng_seed_state(None),
                Some([Item::Atomic(a)]) => crate::ctx::rng_seed_state(Some(a)),
                Some(_) => return Err(XdmError::new("XPTY0004", "fn:random-number-generator: the seed is not one atomic value")),
            };
            Ok(crate::ctx::rng_map(seed, cx.dynx()))
        }
        NormalizeUnicode => {
            let s = match arg(0) {
                [] => std::string::String::new(),
                a => string_param(a, "fn:normalize-unicode: the argument")?,
            };
            let form = match opt(1) {
                None => "NFC".to_string(),
                Some(f) => string_param(f, "fn:normalize-unicode: the form")?.trim_matches(' ').to_uppercase(),
            };
            // metered: its growth asked for, the deadline read (cl plan-0469)
            use xdm::unicode::{normalize_metered as normalize, Form};
            Ok(rt::string(&match form.as_str() {
                "" => s,
                "NFC" => normalize(&s, Form::Nfc)?,
                "NFD" => normalize(&s, Form::Nfd)?,
                "NFKC" => normalize(&s, Form::Nfkc)?,
                "NFKD" => normalize(&s, Form::Nfkd)?,
                // optional in 3.1 and 4.0 alike; xdm::unicode::Form::FullyNormalized
                // cites both (cl plan-0057, plan-0064 S1)
                "FULLY-NORMALIZED" => normalize(&s, Form::FullyNormalized)?,
                other => return Err(XdmError::new("FOCH0003", format!("fn:normalize-unicode: unsupported normalization form \"{other}\""))),
            }))
        }
        Serialize => crate::serfn::serialize(arg(0), opt(1), cx),
        CollationKey => {
            let c = resolve_collation(opt(1), false, cx)?;
            let s = string_param(arg(0), "fn:collation-key: the key")?;
            // metered: its key asked for, the deadline read (cl plan-0469)
            Ok(vec![Item::Atomic(AtomicValue::Base64Binary(xdm::collation::key_octets_metered(&s, c.as_ref())?.into()))])
        }
        ContainsToken => {
            let c = resolve_collation(opt(2), false, cx)?;
            let token = string_param(arg(1), "fn:contains-token: the token")?;
            let t = token.trim_matches(|c| matches!(c, ' ' | '\t' | '\n' | '\r'));
            if t.is_empty() {
                return Ok(rt::boolean(false));
            }
            let mut found = false;
            for i in arg(0) {
                let s = i.string_value()?;
                if s.split([' ', '\t', '\n', '\r']).any(|w| collate(w, t, c.as_ref()).is_eq()) {
                    found = true;
                }
            }
            Ok(rt::boolean(found))
        }
        Unordered => Ok(arg(0).to_vec()),
        // the value, unchanged; the trace is the host's to show, and this
        // library has no host log
        Trace => Ok(arg(0).to_vec()),
        DefaultCollation => Ok(rt::string(cx.dynx().default_collation.borrow().as_deref().unwrap_or(CODEPOINT))),
        DefaultLanguage => Ok(vec![Item::Atomic(cast_atomic(AtomicValue::string(cx.dynx().default_language.borrow().as_deref().unwrap_or("en")), "language")?)]),
        // fn:jkey and fn:jvalue ($input as jnode()? := .) and
        // array:of-members ($input as jnode()*), in a port whose kernel has
        // no JNode (cl plan-0234, David's decision 351): the call door coerces
        // a supplied argument to its declared JNode type, which nothing here
        // matches, so an item is XPTY0004 there and only the empty sequence
        // reaches the body, which trusts it — `If $input is the empty
        // sequence, the function returns the empty sequence' (spec:fn-40#func-jkey “fn:jkey”,
        // spec:fn-40#func-jvalue “fn:jvalue”);
        // `array:of-members(())' is `[]' (spec:fn-40#func-array-of-members “array:of-members”), each member a JNode's
        // jvalue and no JNode reaching it. The context value has no door: read
        // here, it `is not an instance of the sequence type jnode()?' unless
        // it is empty, XPTY0004 (and absent, XPDY0002, the focus's own).
        JKey | JValue if a.is_empty() => {
            if context_arg(f, "fn:jkey/jvalue")?.is_empty() {
                Ok(Vec::new())
            } else {
                Err(XdmError::new("XPTY0004", "the context value is not an instance of jnode()? (this port has no JNode)"))
            }
        }
        JKey | JValue => Ok(Vec::new()),
        // F&O 4.0's fn:collation: `a string in the form of a URI with the
        // scheme and path http://www.w3.org/2013/collation/UCA followed by an
        // optional query part', a `keyword=value' an entry in the map's
        // order, a boolean written yes or no, every key as it is given (the
        // option conventions' undescribed-key refusal excepted) — the CL
        // engine's FN:|COLLATION| (cl plan-0429), which QT4
        // fn-collation-UCA-002, -011, -018 and -802 read; a key not a string,
        // a URI or untyped, or a value not castable to xs:string, XPTY0004
        // (cl plan-0666)
        CollationOf => {
            let Some(Item::Map(m)) = arg(0).first().filter(|_| arg(0).len() == 1) else {
                return Err(XdmError::new("XPTY0004", "fn:collation: the options are not one map"));
            };
            let mut parameters = Vec::with_capacity(m.entries.len());
            for (k, v) in &m.entries {
                let key = match k {
                    AtomicValue::String(s, _) | AtomicValue::AnyUri(s) | AtomicValue::UntypedAtomic(s) => s.to_string(),
                    other => return Err(XdmError::new("XPTY0004", format!("fn:collation: the option key {} is not a string, a URI or untyped", other.type_name()))),
                };
                let value = match v.as_slice() {
                    [Item::Atomic(AtomicValue::Boolean(b))] => if *b { "yes".to_string() } else { "no".to_string() },
                    [Item::Atomic(a)] => a.string_value(),
                    _ => return Err(XdmError::new("XPTY0004", format!("fn:collation: the value of the option {key} is not castable to xs:string"))),
                };
                parameters.push(format!("{key}={value}"));
            }
            let uca = "http://www.w3.org/2013/collation/UCA";
            Ok(rt::string(&if parameters.is_empty() { uca.to_string() } else { format!("{uca}?{}", parameters.join(";")) }))
        }
        ArrayOfMembers => Ok(vec![rt::array_item(Vec::new())]),
        // F&O 4.0 fn:siblings($node as node()? := .): `If $node is a child
        // of some parent GNode P, the function returns all the children of
        // P' in document order, else $node alone — a parentless node, an
        // attribute or a namespace node (its parent's children are not its
        // siblings); () for (). The engine's FN:|siblings| asking
        // NAV:PARENT-IF-CHILD. The declared node()? refuses a supplied
        // non-node at the call door; the context value is read here.
        Siblings => {
            let v = match opt(0) {
                Some(v) => v.to_vec(),
                None => context_arg(f, "fn:siblings")?,
            };
            match v.as_slice() {
                [] => Ok(Vec::new()),
                [Item::Node(n)] => Ok(match n.parent().filter(|_| !matches!(n.kind(), xdm::NodeKind::Attribute | xdm::NodeKind::Namespace)) {
                    Some(p) => p.children().map(Item::Node).collect(),
                    None => vec![Item::Node(*n)],
                }),
                _ => Err(XdmError::new("XPTY0004", "fn:siblings: $node is node()?")),
            }
        }
        // F&O 4.0 fn:type-of($value as item()*): `empty-sequence()' for
        // (), else the distinct item type strings in order of first
        // appearance, one alone or `(a|b)' for several, then `+' for more
        // than one item (the engine's FN:|type-of|, %ITEM-TYPE-STRING)
        TypeOf => {
            let items = arg(0);
            let mut types: Vec<&'static str> = Vec::new();
            for i in items {
                let t = item_type_string(i);
                if !types.contains(&t) {
                    types.push(t);
                }
            }
            Ok(rt::string(&match types.as_slice() {
                [] => "empty-sequence()".to_string(),
                [one] => format!("{one}{}", if items.len() > 1 { "+" } else { "" }),
                several => format!("({})+", several.join("|")),
            }))
        }
        // spec:fn-40#func-atomic-type-annotation “fn:atomic-type-annotation”:
        // `returns a record containing information about the type
        // annotation of an atomic item' — the value atomized, one item
        // (the parameter is xs:anyAtomicType), its type's record
        // (ctx::schema_type_map; the engine's %ST-TYPE-OF-ATOM). An
        // xs:dateTimeStamp is the kernel's xs:dateTime (xdm rt/coerce.rs),
        // so its record is xs:dateTime's (cl plan-0368, named)
        AtomicTypeAnnotation => match atomize(arg(0).to_vec())?.as_slice() {
            [Item::Atomic(a)] => Ok(crate::ctx::schema_type_map(type_local(a), cx.dynx())),
            [] => Err(XdmError::new("XPTY0004", "fn:atomic-type-annotation: an atomic item is required, not the empty sequence")),
            _ => Err(XdmError::new("XPTY0004", "fn:atomic-type-annotation: one atomic item is required")),
        },
        // F&O 4.0 fn:jtree: `a root JNode whose jvalue property is $input' —
        // a JNode, which this port has not (decision 351): not yet
        JTree => Err(XdmError::new(crate::plan::NOT_YET, "JNode: fn:jtree's root JNode (fn:jtree's JNodes, which this port has not)")),
        // the dynamic context's environment variables (F&O 3.1 §14.6.8: which
        // are exposed is implementation-defined): the run's, as the CL driver
        // binds them and the export's header carries them (cl plan-0249)
        AvailableEnvironmentVariables => Ok(cx.dynx().environment_variables.borrow().iter().map(|(n, _)| Item::Atomic(AtomicValue::string(n))).collect()),
        EnvironmentVariable => {
            let name = string_param(arg(0), "fn:environment-variable: the name")?;
            Ok(cx.dynx().environment_variables.borrow().iter().find(|(n, _)| *n == name).map(|(_, v)| Item::Atomic(AtomicValue::string(v))).into_iter().collect())
        }
        ParseIetfDate => {
            let s = match arg(0) {
                [] => return Ok(Vec::new()),
                s => string_param(s, "fn:parse-ietf-date: the value")?,
            };
            let refuse = || XdmError::new("FORG0010", format!("fn:parse-ietf-date: \"{s}\" is not a date in the grammar of F&O 3.1 §9.9.1"));
            let lex = crate::ietf::components(&s).ok_or_else(refuse)?;
            Ok(vec![Item::Atomic(cast_atomic(AtomicValue::string(&lex), "dateTime").map_err(|_| refuse())?)])
        }
        ParseJson | JsonDoc | JsonToXml => {
            let (o, _) = crate::jsonfn::read_options(opt(1), b == JsonToXml, cx)?;
            let text = match arg(0) {
                [] => return Ok(Vec::new()),
                s => string_param(s, "a JSON function's input")?,
            };
            match b {
                ParseJson => crate::jsonfn::parse(&text, &o),
                JsonDoc => crate::jsonfn::parse(&crate::docs::json_text_of(&text, cx)?, &o),
                _ => crate::jsonfn::json_to_xml(&text, &o, cx),
            }
        }
        XmlToJson => crate::jsonfn::xml_to_json(arg(0), opt(1)),
        Math(name) => {
            // xs:double? arguments by the conversion rules; the empty
            // sequence answers empty (pow's exponent excepted)
            let num = |s: &[Item<'d>], what: &str| -> XdmResult<Option<f64>> {
                match atomize(s.to_vec())?.as_slice() {
                    [] => Ok(None),
                    [Item::Atomic(a)] => match convert_atomic(a.clone(), "double", false)? {
                        AtomicValue::Double(d) => Ok(Some(d)),
                        _ => Err(XdmError::new("XPTY0004", format!("math:{name}: {what} is not numeric"))),
                    },
                    _ => Err(XdmError::new("XPTY0004", format!("math:{name}: {what} is more than one item"))),
                }
            };
            if name == "pi" {
                return Ok(rt::double(std::f64::consts::PI));
            }
            let Some(x) = num(arg(0), "the argument")? else { return Ok(Vec::new()) };
            Ok(rt::double(match name {
                "exp" => x.exp(),
                "exp10" => 10f64.powf(x),
                "log" => x.ln(),
                "log10" => x.log10(),
                "sqrt" => x.sqrt(),
                "sin" => x.sin(),
                "cos" => x.cos(),
                "tan" => x.tan(),
                "asin" => x.asin(),
                "acos" => x.acos(),
                "atan" => x.atan(),
                "pow" => {
                    let y = num(arg(1), "the exponent")?.ok_or_else(|| XdmError::new("XPTY0004", "math:pow: the exponent is the empty sequence"))?;
                    x.powf(y)
                }
                _ => {
                    let y = num(arg(1), "the second argument")?.ok_or_else(|| XdmError::new("XPTY0004", "math:atan2: the second argument is the empty sequence"))?;
                    x.atan2(y)
                }
            }))
        }
        Doc => crate::docs::doc(arg(0), cx),
        DocAvailable => crate::docs::doc_available(arg(0), cx),
        UnparsedText => crate::docs::unparsed_text(arg(0), opt(1), cx),
        UnparsedTextLines => crate::docs::unparsed_text_lines(arg(0), opt(1), cx),
        UnparsedTextAvailable => crate::docs::unparsed_text_available(arg(0), opt(1), cx),
        Collection => crate::docs::collection(opt(0), cx),
        UriCollection => crate::docs::uri_collection(opt(0), cx),
        DocumentUri => match opt(0) {
            Some(s) => crate::docs::document_uri(s, cx),
            None => crate::docs::document_uri(&context_arg(cx, "fn:document-uri")?, cx),
        },
        BaseUri => {
            let v = match opt(0) {
                Some(s) => rt::fn_base_uri_body(s)?,
                None => rt::fn_base_uri_body(&context_arg(cx, "fn:base-uri")?)?,
            };
            Ok(v.into_iter().map(|i| Item::Atomic(AtomicValue::AnyUri(i.string_value().unwrap_or_default().into()))).collect())
        }
        StaticBaseUri => Ok(cx.dynx().base.borrow().as_ref().map(|b| vec![Item::Atomic(AtomicValue::AnyUri(b.as_str().into()))]).unwrap_or_default()),
        ResolveUri => {
            let rel = match arg(0) {
                [] => return Ok(Vec::new()),
                s => string_param(s, "fn:resolve-uri: the relative URI")?,
            };
            let base = match opt(1) {
                None => None,
                Some(s) => Some(string_param(s, "fn:resolve-uri: the base")?),
            };
            let sb = cx.dynx().base.borrow().clone();
            Ok(vec![Item::Atomic(AtomicValue::AnyUri(crate::docs::resolve_uri(&rel, base.as_deref(), sb.as_deref())?.into()))])
        }
        EncodeForUri | IriToUri | EscapeHtmlUri => {
            let s = match arg(0) {
                [] => std::string::String::new(),
                s => string_param(s, "a URI-escaping function's argument")?,
            };
            let keep = match b {
                EncodeForUri => crate::docs::encode_for_uri,
                IriToUri => crate::docs::iri_to_uri,
                _ => crate::docs::escape_html_uri,
            };
            Ok(rt::string(&crate::docs::escape(&s, keep)))
        }
        ForEach => crate::hof::for_each(arg(0), arg(1), cx),
        Filter => crate::hof::filter(arg(0), arg(1), cx),
        Every => crate::hof::quantified(arg(0), opt(1), true, cx),
        SomeOf => crate::hof::quantified(arg(0), opt(1), false, cx),
        FoldLeft => crate::hof::fold_left(arg(0), arg(1), arg(2), cx),
        FoldRight => crate::hof::fold_right(arg(0), arg(1), arg(2), cx),
        ForEachPair => crate::hof::for_each_pair(arg(0), arg(1), arg(2), cx),
        Sort => crate::hof::sort(arg(0), opt(1), opt(2), cx),
        Apply => crate::hof::apply(arg(0), arg(1), cx),
        ArrayForEach => crate::hof::array_for_each(arg(0), arg(1), cx),
        ArrayFilter => crate::hof::array_filter(arg(0), arg(1), cx),
        ArrayFoldLeft => crate::hof::array_fold(arg(0), arg(1), arg(2), true, cx),
        ArrayFoldRight => crate::hof::array_fold(arg(0), arg(1), arg(2), false, cx),
        ArrayForEachPair => crate::hof::array_for_each_pair(arg(0), arg(1), arg(2), cx),
        ArraySort => crate::hof::array_sort(arg(0), opt(1), opt(2), cx),
        MapForEach => crate::hof::map_for_each(arg(0), arg(1), cx),
        MapFind => crate::hof::map_find(arg(0), arg(1)),
        FormatInteger => {
            let n = match prim(atomize(arg(0).to_vec())?).as_slice() {
                [] => return Ok(rt::string("")),
                [Item::Atomic(AtomicValue::Integer(i))] => i.clone(),
                [Item::Atomic(AtomicValue::UntypedAtomic(s))] => Int::parse(s.trim()).ok_or(()).map_err(|_| XdmError::new("FORG0001", format!("fn:format-integer: \"{s}\" is not an integer")))?,
                _ => return Err(XdmError::new("XPTY0004", "fn:format-integer: the value is not one xs:integer")),
            };
            let picture = string_param(arg(1), "fn:format-integer: the picture")?;
            let lang = match opt(2) {
                None | Some([]) => None,
                Some(s) => Some(string_param(s, "fn:format-integer: the language")?),
            };
            Ok(rt::string(&crate::fmtdate::format_integer(&n, &picture, lang.as_deref())?))
        }
        FormatDt(kind) => {
            let Some(v) = temporal_arg(arg(0), kind, "fn:format-date/time/dateTime")? else { return Ok(Vec::new()) };
            let v = wrap(kind, v);
            let picture = string_param(arg(1), "fn:format-date/time/dateTime: the picture")?;
            let optional = |i: usize| -> XdmResult<Option<std::string::String>> {
                match opt(i) {
                    None | Some([]) => Ok(None),
                    Some(s) => string_param(s, "fn:format-date/time/dateTime: an optional argument").map(Some),
                }
            };
            let (lang, cal, place) = (optional(2)?, optional(3)?, optional(4)?);
            let k = match kind {
                DateKind::Date => crate::fmtdate::Kind::Date,
                DateKind::Time => crate::fmtdate::Kind::Time,
                DateKind::DateTime => crate::fmtdate::Kind::DateTime,
            };
            Ok(rt::string(&crate::fmtdate::format_dt(&v, &picture, k, lang.as_deref(), cal.as_deref(), place.as_deref())?))
        }
        FormatNumber => {
            let picture = match arg(1) {
                [Item::Atomic(a @ (AtomicValue::String(..) | AtomicValue::UntypedAtomic(_) | AtomicValue::AnyUri(_)))] => a.string_value(),
                _ => return Err(XdmError::new("XPTY0004", "fn:format-number: the picture is not one xs:string")),
            };
            let df = decimal_format(opt(2), cx)?;
            crate::fmtnum::format_number(arg(0), &picture, &df)
        }
        QNameFn => {
            let stringish = |s: &[Item<'d>]| s.iter().all(|i| matches!(i, Item::Atomic(AtomicValue::String(..) | AtomicValue::UntypedAtomic(_) | AtomicValue::AnyUri(_))));
            if !stringish(arg(0)) || !stringish(arg(1)) {
                return Err(XdmError::new("XPTY0004", "fn:QName: an argument is not a string"));
            }
            let uri = opt_string(arg(0))?;
            let lex = match arg(1) {
                [one] => one.string_value()?,
                _ => return Err(XdmError::new("XPTY0004", "fn:QName: the lexical QName is not one string")),
            };
            Ok(vec![Item::Atomic(AtomicValue::QName(make_qname(&uri, &lex)?))])
        }
        Construct(t) if LIST_TYPES.iter().any(|(l, _)| *l == t) => cx.static_ns(|ns| cast_expr(a[0].clone(), t, true, ns)),
        Construct(t) => {
            let atoms = atomize(a[0].clone())?;
            match atoms.as_slice() {
                [] => Ok(Vec::new()),
                [Item::Atomic(v)] => Ok(vec![Item::Atomic(cx.static_ns(|ns| cast_atomic_ns(v.clone(), t, ns))?)]),
                _ => Err(XdmError::new("XPTY0004", format!("xs:{t}: a constructor takes at most one item"))),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn int(s: &str) -> Vec<Item<'static>> {
        vec![Item::Atomic(AtomicValue::Integer(Int::parse(s).unwrap()))]
    }

    /// plan-0025 S1: the xs:integer-derived types read past i64 — an
    /// unsignedLong has its whole value space (K2-NumericGT-1/2), and a
    /// value outside a type's facets is FORG0001, the spec's answer, never
    /// the kernel's limit.
    #[test]
    fn derived_integers_past_i64() {
        let max = cast_atomic(AtomicValue::string("18446744073709551615"), "unsignedLong").unwrap();
        assert_eq!(max.string_value(), "18446744073709551615");
        assert_eq!(max.type_name(), "xs:unsignedLong");
        assert_eq!(cast_atomic(AtomicValue::string("18446744073709551616"), "unsignedLong").unwrap_err().code, "FORG0001");
        assert_eq!(cast_atomic(AtomicValue::string("-1"), "unsignedLong").unwrap_err().code, "FORG0001");
        assert_eq!(cast_atomic(AtomicValue::string("9223372036854775808"), "long").unwrap_err().code, "FORG0001");
        assert_eq!(cast_atomic(AtomicValue::string("-99999999999999999999999"), "negativeInteger").unwrap().string_value(), "-99999999999999999999999");
        assert_eq!(cast_atomic(AtomicValue::Double(-3.4028235E38), "nonPositiveInteger").unwrap().string_value(), "-340282349999999991754788743781432688640");
    }

    /// plan-0025 S2: same-key-008's three lookups — the map's keys are a
    /// float, a double and a decimal, each looked up by its value cast to
    /// xs:decimal, which is exact; and decimal arithmetic past i128.
    #[test]
    fn a_number_is_the_same_key_as_its_exact_decimal() {
        let third_f = AtomicValue::Float(1.0 / 3.0);
        let third_d = AtomicValue::Double(1.0 / 3.0);
        let third_i = rt::arith(&[Item::Atomic(AtomicValue::Integer(1.into()))], &[Item::Atomic(AtomicValue::Integer(3.into()))], Arith::Div, false).unwrap();
        let Item::Atomic(third_i) = third_i[0].clone() else { unreachable!() };
        for k in [&third_f, &third_d, &third_i] {
            let dec = cast_atomic(k.clone(), "decimal").unwrap();
            for other in [&third_f, &third_d, &third_i] {
                assert_eq!(rt::same_key(&dec, other), std::ptr::eq(k, other), "{} as a decimal against {}", k.string_value(), other.string_value());
            }
        }
        assert_eq!(cast_atomic(third_d, "decimal").unwrap().string_value(), "0.333333333333333314829616256247390992939472198486328125");
        let big = |s: &str| vec![Item::Atomic(AtomicValue::Decimal(xdm::value::Decimal::parse(s).unwrap()))];
        let sum = rt::arith(&big("99999999999999999999999999999999999999.5"), &big("0.5"), Arith::Add, false).unwrap();
        assert_eq!(sum[0].string_value().unwrap(), "100000000000000000000000000000000000000");
        let product = rt::arith(&big("12345678901234567890.123"), &big("98765432109876543210.1"), Arith::Mul, false).unwrap();
        assert_eq!(product[0].string_value().unwrap(), "1219326311370217952250846517150901798503.8423");
    }

    /// plan-0025 S1: an integer against a range is decided by the
    /// range's bounds (the CL engine's %INTEGER-VS-BOUNDS), a range on
    /// the left mirroring the operator; anything else is undecided.
    #[test]
    fn an_integer_against_a_range_by_its_bounds() {
        let (lo, hi) = (int("1000000000000000000000"), int("1000000000000010000003"));
        let at = |v: &str, op: Cmp, left: bool| range_compare(&int(v), &lo, &hi, op, left);
        assert_eq!(at("1000000000000000020001", Cmp::Eq, false), Some(true));
        assert_eq!(at("999999999999999999999", Cmp::Eq, false), Some(false));
        assert_eq!(at("1000000000000010000003", Cmp::Lt, false), Some(false));
        assert_eq!(at("1000000000000010000002", Cmp::Lt, false), Some(true));
        assert_eq!(at("1000000000000000000000", Cmp::Gt, false), Some(false));
        // (lo to hi) < v is v > some member: the bottom decides
        assert_eq!(at("1000000000000000000001", Cmp::Lt, true), Some(true));
        assert_eq!(at("1000000000000000000000", Cmp::Lt, true), Some(false));
        // != fails only for a one-member range equal to the value
        assert_eq!(range_compare(&int("5"), &int("5"), &int("5"), Cmp::Ne, false), Some(false));
        assert_eq!(range_compare(&int("5"), &int("5"), &int("6"), Cmp::Ne, false), Some(true));
        // an empty range, or a value that is not one integer: undecided
        assert_eq!(range_compare(&int("5"), &int("6"), &int("5"), Cmp::Eq, false), None);
        assert_eq!(range_compare(&rt::double(5.0), &lo, &hi, Cmp::Eq, false), None);
    }
}
