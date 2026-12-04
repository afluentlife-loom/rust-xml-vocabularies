//! The dynamic context a plan is evaluated in (plan-0018 S1): the focus,
//! the variables in scope, and what the case's environment supplies —
//! external variables (an environment's `$name` sources and params, an
//! assertion's `$result`), the documents a case may load, the static base
//! URI, the closures its inline functions and partial applications made.
//!
//! VARIABLES are resolved at compile time ([`crate::plan`]): a `let`,
//! `for`, `some` or `every` binding, or an inline function's parameter, is
//! a slot in its function's [`Frame`] (Expr::Local, an index into the
//! frame's stack, pushed and popped as the bindings open and close); a
//! variable of an enclosing function an inline function reads is copied
//! into the function item when it is made (Expr::Captured); any other name
//! is an external variable (Expr::Global), looked up in [`Dyn`], and one
//! the static context does not declare is XPST0008 at compile time.
//!
//! FUNCTION ITEMS stay the kernel's defunctionalized [`FnItem`]: an id and
//! captured values. Below [`CLOSURE_BASE`] the id is a row of
//! xdm-generated's FUNCTION_TABLE (a named function reference); at or above
//! it, an index into [`Dyn::closures`] — an inline function's body (shared,
//! `Arc`, so the plan stays `Send + Sync`) or a partial application's
//! placeholder pattern. A closure lives as long as the evaluation's
//! dynamic context, which is as long as any item that names it.

use crate::plan::{Expr, InlineFn};
use crate::types::SeqType;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;
use xdm::arena::TreeArena;
use xdm::rt::{self, FnItem, Focus, Item, Seq};
use xdm::{Document, XdmError, XdmResult};

/// Ids at or above this name a closure of the dynamic context, not a
/// generated table row.
///
/// The technique: spec:doc-rust-plans#defunctionalized (implements) “Function items are numbers”.
pub const CLOSURE_BASE: u32 = 1 << 24;

/// What a closure id stands for.
#[derive(Clone)]
pub enum Closure {
    /// An inline function: its captured values are the item's `captured`.
    Inline(Arc<InlineFn>),
    /// A function of a PACKAGE — a library module fn:load-xquery-module
    /// loaded (plan-0034 S1), a stylesheet fn:transform compiled
    /// (plan-0039) — or an inline function made while that package's
    /// context was in: its body runs in the package's context,
    /// [`Dyn::package_states`]' STATE.
    Package { state: usize, f: Arc<InlineFn> },
    /// A partial application: the item's `captured` is the target function
    /// item, then the fixed arguments in order; PATTERN has one entry per
    /// argument of the target, true where a placeholder stood.
    Partial { pattern: Vec<bool> },
    /// fn:random-number-generator's `next', from STATE.
    RngNext(u64),
    /// fn:random-number-generator's `permute', from STATE.
    RngPermute(u64),
    /// fn:random-number-generator's `take', from STATE: F&O 4.0's, in the
    /// 4.0 map alone (plan-0121 S2).
    RngTake(u64),
    /// A schema-type-record's `base-type' or `primitive-type': the record
    /// of the built-in type named, or the empty sequence for None (cl
    /// plan-0368, 611).
    SchemaType(Option<&'static str>),
    /// A schema-type-record's `matches', for the built-in atomic type named.
    SchemaMatches(&'static str),
    /// A schema-type-record's `constructor', for the built-in atomic type
    /// named.
    SchemaConstructor(&'static str),
}

/// SplitMix64's step: the next state and its output.
pub fn splitmix(state: u64) -> (u64, u64) {
    let s = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = s;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    (s, z ^ (z >> 31))
}

/// fn:random-number-generator's state for SEED, as cl's %RNG-SEED-STATE
/// (src/fn/number.lisp; plan-0127): an integer — xs:integer, a type derived
/// from it, an xs:decimal whose value is whole, each as cl's XT:UNWRAP
/// leaves it — is its own state mod 2^64; any other value is FNV-1a over the
/// CODE POINTS of cl's printed form of it ([`cl_seed_form`]); no seed, or an
/// empty one, is the evaluation's current dateTime, as cl's `(or seed
/// (fn:current-dateTime))'. A duration is its type and canonical value, as
/// cl plan-0141 made it (plan-0142; until then cl hashed its heap address
/// and this port its own mapping).
pub fn rng_seed_state(seed: Option<&xdm::AtomicValue>) -> u64 {
    use xdm::AtomicValue as A;
    let now;
    let a = match seed {
        Some(a) => a,
        None => {
            now = rt::fn_current_datetime();
            match now.first() {
                Some(Item::Atomic(a)) => a,
                _ => unreachable!("fn:current-dateTime is one xs:dateTime"),
            }
        }
    };
    let fnv = |cs: &mut dyn Iterator<Item = u64>| cs.fold(0xcbf2_9ce4_8422_2325_u64, |h, c| (h ^ c).wrapping_mul(0x0100_0000_01b3));
    let whole = match a {
        A::Integer(i) | A::DerivedInteger(i, _) => Some(i.clone()),
        A::Decimal(d) if d.clone().normalized().scale == 0 => Some(d.clone().normalized().unscaled),
        _ => None,
    };
    if let Some(i) = whole {
        let (_, low) = i.div_floor(&xdm::bigint::Int::from_i128(1i128 << 64));
        return low.to_i128().expect("below 2^64") as u64;
    }
    fnv(&mut cl_seed_form(a).expect("every non-integer seed has cl's form").chars().map(|c| c as u64))
}

/// cl's PRIN1-TO-STRING of the Lisp object its engine holds for A, under
/// the image's defaults (*print-pretty* T, *read-default-float-format*
/// SINGLE-FLOAT, *package* COMMON-LISP-USER, 80 columns), read from the
/// image for every type (plan-0127/s1-cl-probes.txt, s1-cl2-probes.txt) —
/// cl's %RNG-SEED-FORM since its plan-0141, the printer variables bound to
/// these. A duration is `#<xs:KIND "CANONICAL">', its type's name
/// upper-cased and its canonical lexical form (cl's DURATION-TO-STRING;
/// plan-0142). A non-whole xs:decimal is its ratio in lowest terms (`3/2'),
/// however it was made (cl boxed a cast's until its plan-0141, plan-0127
/// F2). A whole one is never printed (an integer). Always Some.
pub fn cl_seed_form(a: &xdm::AtomicValue) -> Option<String> {
    use xdm::bigint::Int;
    use xdm::AtomicValue as A;
    use xdm::gregorian::GKind;
    use xdm::value::StrType;
    fn string(s: &str) -> String {
        let mut o = String::from('"');
        for c in s.chars() {
            if c == '"' || c == '\\' {
                o.push('\\');
            }
            o.push(c);
        }
        o.push('"');
        o
    }
    fn typed(name: &str, v: &str) -> String {
        format!("#<xs:{} {v}>", name.trim_start_matches("xs:").to_uppercase())
    }
    fn seconds(v: &xdm::value::DateTimeValue) -> String {
        // cl's seconds a rational: the whole seconds, or their ratio in
        // lowest terms with the fraction's decimal digits
        if v.fraction == 0.0 {
            return v.second.to_string();
        }
        let digits = format!("{}", v.fraction);
        let digits = digits.trim_start_matches("0.");
        let den = Int::pow10(digits.len() as u32);
        let num = Int::from(v.second as i64).mul(&den).add(&Int::parse(digits).expect("digits"));
        ratio(num, den)
    }
    fn ratio(mut num: Int, mut den: Int) -> String {
        for p in [2, 5] {
            let p = Int::from(p);
            loop {
                match (num.div_rem(&p), den.div_rem(&p)) {
                    (Some((qn, rn)), Some((qd, rd))) if rn.is_zero() && rd.is_zero() => {
                        num = qn;
                        den = qd;
                    }
                    _ => break,
                }
            }
        }
        if den == Int::from(1) {
            num.to_string()
        } else {
            format!("{num}/{den}")
        }
    }
    fn tz(v: &xdm::value::DateTimeValue) -> String {
        v.tz.map_or("NIL".to_string(), |m| m.to_string())
    }
    let dt = |s: &str| format!("CL-XML-VOCABULARIES/DATETIME:{s}");
    Some(match a {
        A::String(s, StrType::Str) | A::UntypedAtomic(s) => string(s),
        A::String(s, t) => typed(t.name(), &string(s)),
        A::AnyUri(s) => typed("xs:anyURI", &string(s)),
        A::Boolean(b) => if *b { ":TRUE" } else { ":FALSE" }.to_string(),
        A::Integer(i) | A::DerivedInteger(i, _) => i.to_string(),
        A::Decimal(d) => {
            let d = d.clone().normalized();
            ratio(d.unscaled, Int::pow10(d.scale))
        }
        A::Double(x) if x.is_nan() => ":NAN".to_string(),
        A::Double(x) if x.is_infinite() => if *x > 0.0 { ":+INF" } else { ":-INF" }.to_string(),
        A::Double(x) => sbcl_float(x.to_bits(), 52, 11, "d0", "d"),
        A::Float(x) if x.is_nan() => typed("xs:float", ":NAN"),
        A::Float(x) if x.is_infinite() => typed("xs:float", if *x > 0.0 { ":+INF" } else { ":-INF" }),
        A::Float(x) => sbcl_float(x.to_bits() as u64, 23, 8, "", "e"),
        A::Date(v) => cl_struct(&dt("XPATH-DATE"), &[("YEAR", v.year.to_string()), ("MONTH", v.month.to_string()), ("DAY", v.day.to_string()), ("TIMEZONE", tz(v))], None),
        A::Time(v) => cl_struct(&dt("XPATH-TIME"), &[("HOURS", v.hour.to_string()), ("MINUTES", v.minute.to_string()), ("SECONDS", seconds(v)), ("TIMEZONE", tz(v))], None),
        A::DateTime(v) => cl_struct(
            &dt("XPATH-DATETIME"),
            &[
                ("YEAR", v.year.to_string()),
                ("MONTH", v.month.to_string()),
                ("DAY", v.day.to_string()),
                ("HOURS", v.hour.to_string()),
                ("MINUTES", v.minute.to_string()),
                ("SECONDS", seconds(v)),
                ("TIMEZONE", tz(v)),
            ],
            None,
        ),
        A::G(k, v) => {
            let (name, slots): (&str, Vec<(&str, String)>) = match k {
                GKind::Year => ("XPATH-GYEAR", vec![("YEAR", v.year.to_string())]),
                GKind::YearMonth => ("XPATH-GYEARMONTH", vec![("YEAR", v.year.to_string()), ("MONTH", v.month.to_string())]),
                GKind::Month => ("XPATH-GMONTH", vec![("MONTH", v.month.to_string())]),
                GKind::MonthDay => ("XPATH-GMONTHDAY", vec![("MONTH", v.month.to_string()), ("DAY", v.day.to_string())]),
                GKind::Day => ("XPATH-GDAY", vec![("DAY", v.day.to_string())]),
            };
            let mut slots = slots;
            slots.push(("TIMEZONE", tz(v)));
            cl_struct(&dt(name), &slots, None)
        }
        A::QName(q) => cl_struct(
            "CL-XML-VOCABULARIES/FN:XPATH-QNAME",
            &[
                ("NAMESPACE", string(q.namespace.as_deref().unwrap_or(""))),
                ("LOCAL-NAME", string(&q.local)),
                ("PREFIX", string(q.prefix.as_deref().unwrap_or(""))),
            ],
            None,
        ),
        A::HexBinary(o) => cl_struct("CL-XML-VOCABULARIES/TYPES:HEX-BINARY", &[], Some(o)),
        A::Base64Binary(o) => cl_struct("CL-XML-VOCABULARIES/TYPES:BASE64-BINARY", &[], Some(o)),
        A::Duration(d) => typed(d.kind.type_name(), &string(&d.canonical())),
    })
}

/// SBCL's pretty printing of a structure at column 0 (its 80 columns): a
/// logical block `#S(' NAME … `)' with a LINEAR newline before each slot,
/// so either the whole of it fits on the line or every slot starts its own,
/// indented 3, its trailing space dropped. OCTETS, when given, is the last
/// slot, :OCTETS, an octet vector: a block `#(' … `)' of FILL newlines,
/// each element kept on the line while the line, through the next
/// element's trailing space (through the closing parentheses, for the
/// last), fits in 80, and otherwise starting a line under the first.
fn cl_struct(name: &str, slots: &[(&str, String)], octets: Option<&[u8]>) -> String {
    const MARGIN: usize = 80;
    let width = |s: &str| s.chars().count();
    let elems: Vec<String> = octets.map_or(Vec::new(), |o| o.iter().map(u8::to_string).collect());
    let vector = |e: &[String]| format!("#({})", e.join(" "));
    let mut flat = format!("#S({name}");
    for (k, v) in slots {
        flat.push_str(&format!(" :{k} {v}"));
    }
    if octets.is_some() {
        flat.push_str(&format!(" :OCTETS {}", vector(&elems)));
    }
    flat.push(')');
    if width(&flat) <= MARGIN {
        return flat;
    }
    let mut out = format!("#S({name}");
    for (k, v) in slots {
        out.push_str(&format!("\n   :{k} {v}"));
    }
    if octets.is_some() {
        out.push_str("\n   :OCTETS #(");
        let indent = width("   :OCTETS #(");
        let mut col = indent;
        for (i, e) in elems.iter().enumerate() {
            if i > 0 {
                let last = i + 1 == elems.len();
                // the column the next newline (or the output's end) is at
                let reach = col + 1 + width(e) + if last { 2 } else { 1 };
                if reach > MARGIN {
                    out.push('\n');
                    out.push_str(&" ".repeat(indent));
                    col = indent;
                } else {
                    out.push(' ');
                    col += 1;
                }
            }
            out.push_str(e);
            col += width(e);
        }
        out.push(')');
    }
    out.push(')');
    out
}

/// SBCL's PRIN1 of a finite float from its BITS (MANT mantissa bits, EXP
/// exponent bits) with *read-default-float-format* SINGLE-FLOAT: FIXED
/// (the fixed notation's suffix, `d0' for a double) and EXPO (the exponent
/// marker). Its digits are SBCL's FLONUM-TO-DIGITS, Burger and Dybvig's
/// free-format algorithm, as SBCL runs it: a subnormal's significand
/// normalized to the full precision first (so least-positive-double-float
/// prints `4.9406564584124654d-324', not `5'), an exact tie's last digit
/// rounded up; fixed notation for 1e-3 ≤ |x| < 1e7, else d.ddd and the
/// exponent (plan-0127/s1-floats.tsv: 6,599 forms, all reproduced).
fn sbcl_float(bits: u64, mant: u32, exp: u32, fixed: &str, expo: &str) -> String {
    use xdm::bigint::Int;
    let neg = bits >> (mant + exp) & 1 == 1;
    let biased = (bits >> mant) & ((1 << exp) - 1);
    let frac = bits & ((1 << mant) - 1);
    let sign = if neg { "-" } else { "" };
    if biased == 0 && frac == 0 {
        return format!("{sign}0.0{fixed}");
    }
    let p = mant + 1;
    let bias = (1i64 << (exp - 1)) - 1 + mant as i64;
    let (mut f, mut e) = if biased == 0 { (frac, 1 - bias) } else { (frac | 1 << mant, biased as i64 - bias) };
    if biased == 0 {
        let shift = p - (64 - f.leading_zeros());
        f <<= shift;
        e -= shift as i64;
    }
    let even = f % 2 == 0;
    let two = Int::from(2);
    let ten = Int::from(10);
    let fi = Int::from_u64(f);
    let hidden = f == 1 << mant;
    let (mut r, mut s, mut mp, mut mm) = if e >= 0 {
        let be = two.pow(e as u32);
        if !hidden {
            (fi.mul(&be).mul(&two), two.clone(), be.clone(), be)
        } else {
            let mp = be.mul(&two);
            (fi.mul(&mp).mul(&two), Int::from(4), mp, be)
        }
    } else if !hidden {
        (fi.mul(&two), two.pow((1 - e) as u32), Int::from(1), Int::from(1))
    } else {
        (fi.mul(&Int::from(4)), two.pow((2 - e) as u32), two.clone(), Int::from(1))
    };
    let mut k: i32 = 0;
    loop {
        let rm = r.add(&mp);
        if rm > s || (even && rm == s) {
            s = s.mul(&ten);
            k += 1;
        } else {
            break;
        }
    }
    loop {
        let x = r.add(&mp).mul(&ten);
        if r.sub(&mm).signum() > 0 && (x < s || (!even && x == s)) {
            k -= 1;
            r = r.mul(&ten);
            mp = mp.mul(&ten);
            mm = mm.mul(&ten);
        } else {
            break;
        }
    }
    let mut digits = String::new();
    loop {
        let (d, rest) = r.mul(&ten).div_rem(&s).expect("a positive divisor");
        r = rest;
        mp = mp.mul(&ten);
        mm = mm.mul(&ten);
        let d = d.to_i64().expect("a digit");
        let tc1 = r < mm || (even && r == mm);
        let rm = r.add(&mp);
        let tc2 = rm > s || (even && rm == s);
        if !(tc1 || tc2) {
            digits.push(char::from(b'0' + d as u8));
            continue;
        }
        let d = if tc2 && (!tc1 || r.mul(&two) >= s) { d + 1 } else { d };
        digits.push(char::from(b'0' + d as u8));
        break;
    }
    let n = digits.len() as i32;
    let body = if (-2..=7).contains(&k) {
        let fixed_digits = if k <= 0 {
            format!("0.{}{digits}", "0".repeat(-k as usize))
        } else if k >= n {
            format!("{digits}{}.0", "0".repeat((k - n) as usize))
        } else {
            format!("{}.{}", &digits[..k as usize], &digits[k as usize..])
        };
        format!("{fixed_digits}{fixed}")
    } else {
        let rest = if n > 1 { &digits[1..] } else { "0" };
        format!("{}.{rest}{expo}{}", &digits[..1], k - 1)
    };
    format!("{sign}{body}")
}

/// fn:random-number-generator's map from STATE (F&O 3.1 §4.9.1): its
/// number in [0, 1), and `next' and `permute' as function items of the
/// evaluation's closures; under 4.0 `take' too (F&O 4.0's
/// random-number-generator-record; 3.1's has three entries and no more,
/// as cl's %RNG-MAP gives each version its own).
pub fn rng_map<'d>(state: u64, d: &Dyn<'d>) -> Seq<'d> {
    let (advanced, out) = splitmix(state);
    let number = (out >> 11) as f64 / (1u64 << 53) as f64;
    let next = d.register(Closure::RngNext(state));
    // permute walks from the ADVANCED state, next()'s, as cl's %RNG-MAP
    // gives %RNG-PERMUTE (plan-0127 S2b); take from this generator's own
    let permute = d.register(Closure::RngPermute(advanced));
    let mut m = rt::XMap::default();
    m.entries.push((xdm::AtomicValue::string("number"), rt::double(number)));
    m.entries.push((xdm::AtomicValue::string("next"), rt::function_item(next, 0, None, Vec::new())));
    m.entries.push((xdm::AtomicValue::string("permute"), rt::function_item(permute, 1, None, Vec::new())));
    if d.xp40.get() {
        let take = d.register(Closure::RngTake(state));
        m.entries.push((xdm::AtomicValue::string("take"), rt::function_item(take, 1, None, Vec::new())));
    }
    vec![rt::map_item(m)]
}

/// fn:random-number-generator's record, as RECORD_FIELDS_40 names it.
pub const RNG_RECORD: &str = "random-number-generator-record";

/// fn:schema-type-record, as RECORD_FIELDS_40 names it.
pub const SCHEMA_TYPE_RECORD: &str = "schema-type-record";

/// The fn:schema-type-record (spec:fn-40#schema-type-record “Record
/// fn:schema-type-record”) of the built-in type TY — an atomic type of
/// the generated spine (xdm_generated::atomic_types), `anySimpleType' or
/// `anyType' — as the engine's %SCHEMA-TYPE-RECORD builds it from XSD's
/// component properties (src/eval/fn40-schema-types.lisp), every field
/// read here from the spine:
///
///   name                 xs:TY, an xs:QName with the prefix xs
///   is-simple            false for xs:anyType alone
///   base-type            the spine's base; xs:anyAtomicType's
///                        xs:anySimpleType, its xs:anyType, its none
///   primitive-type       an atomic type's primitive, xs:anyAtomicType none
///   variety              `atomic', xs:anyType `mixed', xs:anySimpleType none
///   matches              an atomic type's: is the value an instance of TY
///   constructor          an atomic type's cast, none for xs:anyAtomicType
///                        and the namespace-sensitive xs:QName and xs:NOTATION
///
/// Every one of the record's nine fields is a key, an absent one's value
/// the empty sequence: the engine's record, coerced to
/// fn:schema-type-record (%ST-AS-RECORDS), holds all nine (cl plan-0368's
/// oracle, s1-cl-cells611.txt: `map:keys' the nine for every type). The
/// port has no list or union type and no complex type but xs:anyType, so
/// members and simple-content-type are always empty here.
pub fn schema_type_map<'d>(ty: &'static str, d: &Dyn<'d>) -> Seq<'d> {
    let atomic = xdm_generated::atomic_types::atomic_type(ty);
    let base = match ty {
        "anyType" => None,
        "anySimpleType" => Some("anyType"),
        _ => Some(atomic.and_then(|t| t.base).unwrap_or("anySimpleType")),
    };
    let primitive = atomic.and_then(|t| t.primitive);
    let variety = match ty {
        "anyType" => Some("mixed"),
        "anySimpleType" => None,
        _ => Some("atomic"),
    };
    let thunk = |c: Closure| rt::function_item(d.register(c), 0, None, Vec::new());
    let mut m = rt::XMap::default();
    let mut put = |k: &str, v: Seq<'d>| m.entries.push((xdm::AtomicValue::string(k), v));
    put("name", vec![Item::Atomic(xdm::AtomicValue::QName(xdm::tree::QName::new(Some(crate::types::XS_NS), Some("xs"), ty)))]);
    put("is-simple", rt::boolean(ty != "anyType"));
    put("base-type", thunk(Closure::SchemaType(base)));
    put("primitive-type", if primitive.is_some() { thunk(Closure::SchemaType(primitive)) } else { Vec::new() });
    put("variety", variety.map(rt::string).unwrap_or_default());
    put("members", Vec::new());
    put("simple-content-type", Vec::new());
    put("matches", if atomic.is_some() { rt::function_item(d.register(Closure::SchemaMatches(ty)), 1, None, Vec::new()) } else { Vec::new() });
    let constructible = atomic.is_some() && !matches!(ty, "anyAtomicType" | "QName" | "NOTATION");
    put("constructor", if constructible { rt::function_item(d.register(Closure::SchemaConstructor(ty)), 1, None, Vec::new()) } else { Vec::new() });
    vec![rt::map_item(m)]
}

/// The function fields of F&O 4.0's built-in records whose items the
/// engine builds (cl plan-0112's census, its s0-records.txt; this port's,
/// plan-0116/s0-census.txt): (record, field, F&O 4.0's declared type, as
/// the export's specs/functions-and-operators-40.xml writes it). The 4.0
/// index carries no record (each producer is left out, `record-ref'), so
/// the rows are carried here by hand. This port builds next and permute
/// (rng_map); take, the compiled regex's, the parsed CSV's and the schema
/// type's are carried for the bodies that come, and read by the same
/// conversion (plan-0116 S2).
pub const RECORD_FIELDS_40: &[(&str, &str, &str)] = &[
    (RNG_RECORD, "next", "fn() as random-number-generator-record"),
    (RNG_RECORD, "permute", "fn($s as item()*) as item()*"),
    (RNG_RECORD, "take", "fn($count as xs:nonNegativeInteger) as xs:double*"),
    ("compiled-regex-record", "matches", "fn($s as xs:string) as xs:boolean"),
    ("compiled-regex-record", "tokenize", "fn($s as xs:string) as xs:string*"),
    ("compiled-regex-record", "replace", "fn($s as xs:string, $r as (xs:string | fn($m as xs:untypedAtomic, $g as map((xs:integer | xs:string), xs:untypedAtomic)) as item()?)?) as xs:string"),
    ("compiled-regex-record", "analyze-string", "fn($s as xs:string) as element(fn:analyze-string-result)"),
    ("compiled-regex-record", "matching-segments", "fn($s as xs:string) as fn:matching-segment-record*"),
    ("parsed-csv-structure-record", "get", "fn($r as xs:integer, $c as (xs:integer | xs:string)) as xs:string"),
    ("schema-type-record", "base-type", "fn() as schema-type-record?"),
    ("schema-type-record", "primitive-type", "(fn() as schema-type-record)?"),
    ("schema-type-record", "members", "(fn() as schema-type-record*)?"),
    ("schema-type-record", "simple-content-type", "(fn() as schema-type-record)?"),
    ("schema-type-record", "matches", "(fn($v as xs:anyAtomicType) as xs:boolean)?"),
    ("schema-type-record", "constructor", "(fn($v as xs:anyAtomicType?) as xs:anyAtomicType*)?"),
];

/// The parameter types RECORD's function FIELD declares (RECORD_FIELDS_40),
/// as this port's sequence types; None for a field it does not carry, or
/// whose parameter is a choice no SeqType renders (the compiled regex's
/// replace $r, the parsed CSV's get $c), as the 4.0 index leaves a choice
/// out. Read once, as cl memoises RECORD-FIELD-PARAMETER-TYPES: a field
/// call pays a scan of the rows' names, not a reading.
pub fn record_field_parameters(record: &str, field: &str) -> Option<&'static [SeqType]> {
    static READ: std::sync::OnceLock<Vec<Option<Vec<SeqType>>>> = std::sync::OnceLock::new();
    let read = READ.get_or_init(|| RECORD_FIELDS_40.iter().map(|(r, f, _)| read_record_field(r, f)).collect());
    let i = RECORD_FIELDS_40.iter().position(|(r, f, _)| *r == record && *f == field)?;
    read[i].as_deref()
}

/// RECORD's FIELD's parameter types, read by hand from its row's text.
fn read_record_field(record: &str, field: &str) -> Option<Vec<SeqType>> {
    use crate::types::{ItemT, Occ};
    let atomic = |t, occ| SeqType { item: Some(ItemT::Atomic(t)), occ };
    Some(match (record, field) {
        (RNG_RECORD, "next") => Vec::new(),
        (RNG_RECORD, "permute") => vec![SeqType::any()],
        (RNG_RECORD, "take") => vec![atomic("nonNegativeInteger", Occ::One)],
        ("compiled-regex-record", "matches" | "tokenize" | "analyze-string" | "matching-segments") => vec![atomic("string", Occ::One)],
        ("schema-type-record", "base-type" | "primitive-type" | "members" | "simple-content-type") => Vec::new(),
        ("schema-type-record", "matches") => vec![atomic("anyAtomicType", Occ::One)],
        ("schema-type-record", "constructor") => vec![atomic("anyAtomicType", Occ::Opt)],
        _ => return None,
    })
}

/// ARGS, a call's arguments to RECORD's function FIELD, each converted to
/// the parameter type the field declares (record_field_parameters) by the
/// function conversion rules ([`coerce`], call_inline's conversion):
/// XPTY0004 for a value outside the type, an untyped value cast. A dynamic
/// call converts `each argument value … to the corresponding parameter type
/// in FI's signature' (spec:xpath-40#id-eval-dynamic-function-call “Evaluating Dynamic Function Calls”), and function coercion does not
/// wrap an item here ([`coerce`] answers the item itself), so every route —
/// a direct call, fn:apply, a callback, a partial application — reaches the
/// field's body through call_fn, which calls this first (cl plan-0112's
/// CONVERT-RECORD-FIELD-ARGUMENTS; plan-0116 S2). A parameter of item()*
/// admits every value and is not walked.
pub fn record_field_arguments<'d>(record: &str, field: &str, args: Vec<Seq<'d>>, d: &Dyn<'d>) -> XdmResult<Vec<Seq<'d>>> {
    let params = record_field_parameters(record, field).ok_or_else(|| crate::plan::not_yet_error("record field", format!("{record}'s {field}")))?;
    if params.iter().all(|t| *t == SeqType::any()) {
        return Ok(args);
    }
    args.into_iter()
        .zip(params)
        .enumerate()
        // the message formatted only when it is raised: a field call pays
        // no allocation for it (plan-0121 S2)
        .map(|(k, (v, t))| if *t == SeqType::any() { Ok(v) } else { coerce(v, t, format_args!("argument {} of the {record}'s {field}", k + 1), d) })
        .collect()
}

/// Where the documents of a case come from: the export's files by path, and
/// the URIs that name them.
pub trait DocSource {
    /// The corpus path an absolute URI names, if any.
    fn path_of(&self, uri: &str) -> Option<String>;
    /// The bytes of a file under the corpus.
    fn bytes(&self, path: &str) -> Option<&[u8]>;
    /// The encoding a resource at URI was declared with, if any.
    fn encoding_of(&self, uri: &str) -> Option<String> {
        let _ = uri;
        None
    }
    /// The same file, read as a stream (cl plan-0699): a host whose
    /// documents are files opens it, and holds none of it.
    fn open(&self, path: &str) -> Option<Box<dyn std::io::Read>> {
        self.bytes(path).map(|b| Box::new(std::io::Cursor::new(b.to_vec())) as Box<dyn std::io::Read>)
    }
    /// The external entity or DTD subset at URI that one of its documents
    /// names (cl plan-0699): none, the default, leaves them to xdm::dtd's
    /// rules, which refuse what no host supplied (cl plan-0442).
    fn entity(&self, uri: &str) -> Option<Vec<u8>> {
        let _ = uri;
        None
    }
    /// The URI a file under the corpus has.
    fn uri_of(&self, path: &str) -> String {
        path.to_string()
    }
}

/// The host's limits on one evaluation (cl plan-0445, decision 717(c);
/// cl plan-0433 F3 C4): None, no limit — the default, so an evaluation no
/// host limits is the evaluation it was. Each limit reached is a refusal
/// with the code XPath 3.1 §2.3.1 (and XQuery 3.1 §2.3.1) give a limit the
/// implementation sets, XPDY0130 (`An implementation-dependent limit has
/// been exceeded'), its message led by the quota's NAME ([`QUOTA_STEPS`]
/// …): the spec names no limit, so which limits there are, and their
/// names, are this implementation's.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Quota {
    /// Steps: evaluations of an expression ([`Meter::tick`], at the entry of
    /// every `Expr::eval`) and, since cl plan-0725, what an XSLT stylesheet
    /// can repeat with no expression in it ([`Meter::step`]): a call
    /// ([`Dyn::descend`]) and an item of xsl:for-each or xsl:iterate.
    pub steps: Option<u64>,
    /// Wall time from arming.
    pub deadline: Option<std::time::Duration>,
    /// Heap bytes live on the evaluating thread above their count at
    /// arming (xdm's [`xdm::metered`], which the host installs).
    pub memory: Option<u64>,
    /// The evaluating thread's stack below a point: a host that knows its
    /// stack sets it, so a recursion too deep for it is refused rather than
    /// the process aborted (cl plan-0445 S1, Q4).
    pub stack: Option<StackLimit>,
}

/// BYTES of stack below TOP, an address on the evaluating thread's stack
/// (0: the stack where the evaluation is armed).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StackLimit {
    pub top: usize,
    pub bytes: usize,
}

/// The quotas' names, each first in its refusal's message.
pub const QUOTA_STEPS: &str = "quota-steps";
pub const QUOTA_DEADLINE: &str = xdm::metered::QUOTA_DEADLINE;
pub const QUOTA_MEMORY: &str = xdm::metered::QUOTA_MEMORY;
pub const QUOTA_STACK: &str = "quota-stack";
/// A pending update list's size (cl plan-0445; xpath-ir's `pul`).
pub const QUOTA_UPDATE_LIST: &str = "quota-update-list";
/// The code of every quota's refusal (XPath 3.1 §2.3.1).
pub const QUOTA_CODE: &str = "XPDY0130";

/// E, unless it is a quota's refusal, as RECODE makes it: a door that
/// gives a parse's error its own code passes a quota's on as it is (cl
/// plan-0469: the parse's asks and reads are refused by name).
pub fn unless_quota(e: XdmError, recode: impl FnOnce(XdmError) -> XdmError) -> XdmError {
    if e.code == QUOTA_CODE {
        e
    } else {
        recode(e)
    }
}

/// The quota E refused by, if it is a quota's refusal.
pub fn quota_of(e: &XdmError) -> Option<&'static str> {
    if e.code != QUOTA_CODE {
        return None;
    }
    [QUOTA_STEPS, QUOTA_DEADLINE, QUOTA_MEMORY, QUOTA_STACK, QUOTA_UPDATE_LIST].into_iter().find(|q| e.message.strip_prefix(q).is_some_and(|r| r.starts_with(':')))
}

/// The host guard's name, first in its refusal's text (cl plan-0526): not a
/// quota of the evaluation's, so not among [`quota_of`]'s.
pub const QUOTA_HOST: &str = "quota-host";

/// A reservation's answer (cl plan-0526; the CL engine's RESERVE-EVALUATION,
/// :GRANTED or :WAIT).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reservation {
    Granted,
    Wait,
}

/// THE HOST GUARD (cl plan-0526, decision 859; cl plan-0506 R3): ADMISSION
/// RESERVATION as the CL engine's pool is (DOM's HOST-POOL) — a pool of
/// bytes the host sizes, from which each evaluation reserves its memory
/// ceiling before it starts and to which it releases it after; with room it
/// starts at once, past the pool the host is told to wait, or waits. No
/// allocator-level guard: xdm's counting allocator keeps each thread's
/// count alone, and the ceilings the pool admits are what the meter
/// enforces, so the pool bounds what armed evaluations may hold in all.
#[derive(Debug)]
pub struct HostPool {
    capacity: u64,
    reserved: std::sync::Mutex<u64>,
    freed: std::sync::Condvar,
}

/// What a host was refused by when its pool had no room (cl plan-0526): a
/// verdict on the machine, not the text — not an [`XdmError`], no code, so
/// no XPDY0130 (XPath 3.1 §2.3.1's limit the evaluation exceeded) and no
/// try/catch's; retryable.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HostRefused {
    pub detail: String,
}

impl HostRefused {
    /// True: the same evaluation may be admitted once the pool has room.
    pub fn retryable(&self) -> bool {
        true
    }
}

impl std::fmt::Display for HostRefused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{QUOTA_HOST}: {}", self.detail)
    }
}

impl std::error::Error for HostRefused {}

/// BYTES reserved of a pool, released when dropped — after the evaluation,
/// whatever it answers.
#[derive(Debug)]
pub struct Reserved<'p> {
    pool: &'p HostPool,
    bytes: u64,
}

impl Drop for Reserved<'_> {
    fn drop(&mut self) {
        self.pool.release(self.bytes);
    }
}

impl HostPool {
    /// A pool of BYTES.
    pub fn new(bytes: u64) -> HostPool {
        HostPool { capacity: bytes, reserved: std::sync::Mutex::new(0), freed: std::sync::Condvar::new() }
    }

    /// The bytes the host grants armed evaluations in all.
    pub fn capacity(&self) -> u64 {
        self.capacity
    }

    /// The bytes reserved now.
    pub fn reserved(&self) -> u64 {
        *self.reserved.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Reserve BYTES for one evaluation: Granted while the pool has room,
    /// else Wait — or, with WAIT, block until a release makes room, then
    /// Granted.
    pub fn reserve(&self, bytes: u64, wait: bool) -> Reservation {
        let mut reserved = self.reserved.lock().unwrap_or_else(|e| e.into_inner());
        loop {
            if reserved.saturating_add(bytes) <= self.capacity {
                *reserved += bytes;
                return Reservation::Granted;
            }
            if !wait {
                return Reservation::Wait;
            }
            reserved = self.freed.wait(reserved).unwrap_or_else(|e| e.into_inner());
        }
    }

    /// Release BYTES reserved, waking every host waiting to reserve.
    pub fn release(&self, bytes: u64) {
        let mut reserved = self.reserved.lock().unwrap_or_else(|e| e.into_inner());
        *reserved = reserved.saturating_sub(bytes);
        self.freed.notify_all();
    }

    /// Admit one evaluation of BYTES: its reservation, released when the
    /// guard is dropped, or the host's refusal when the pool has no room
    /// and the host will not WAIT.
    pub fn admit(&self, bytes: u64, wait: bool) -> Result<Reserved<'_>, HostRefused> {
        match self.reserve(bytes, wait) {
            Reservation::Granted => Ok(Reserved { pool: self, bytes }),
            Reservation::Wait => Err(HostRefused {
                detail: format!("the pool holds {} of its {} bytes, and this evaluation reserves {bytes}; the machine is busy, retry", self.reserved(), self.capacity),
            }),
        }
    }
}

/// The conformance runners' quota for every case they run (cl plan-0458,
/// decision 734: the port's bands run under plan-0445's figures, to learn
/// which cases a figure refuses): None unless a runner sets one — no host
/// reads it, and the code's own default is no limit at all.
static CASE_QUOTA: std::sync::Mutex<Option<Quota>> = std::sync::Mutex::new(None);
/// The quota the last refusal named since the runner last asked.
static CASE_TRIP: std::sync::Mutex<Option<&'static str>> = std::sync::Mutex::new(None);

/// Arm every case a runner runs from now with QUOTA (None: none).
pub fn set_case_quota(quota: Option<Quota>) {
    *CASE_QUOTA.lock().unwrap_or_else(|e| e.into_inner()) = quota;
}

/// The runners' quota per case, if one is set.
pub fn case_quota() -> Option<Quota> {
    *CASE_QUOTA.lock().unwrap_or_else(|e| e.into_inner())
}

/// The quota a refusal named since this was last called (a runner's
/// record of which case a figure refused).
pub fn take_case_trip() -> Option<&'static str> {
    CASE_TRIP.lock().unwrap_or_else(|e| e.into_inner()).take()
}

fn note_trip(quota: &'static str) {
    *CASE_TRIP.lock().unwrap_or_else(|e| e.into_inner()) = Some(quota);
}

/// Steps between two checks of the deadline, the heap and the stack.
pub const CHECK_EVERY: u64 = 1024;

/// An address on this thread's stack, here.
pub fn stack_here() -> usize {
    let here = 0u8;
    std::hint::black_box(&here) as *const u8 as usize
}

/// The stack kept free under the recursion the evaluator bounds by the
/// stack (cl plan-0627, decision 1057): below this, the next template,
/// xsl:function or function-item call is refused rather than the stack let
/// run out — the CL engine's DOM:*RECURSION-STACK-RESERVE* (cl plan-0596).
pub const RECURSION_STACK_RESERVE: usize = 256 << 10;

/// The recursion's refusals' names, each first in its message (XPDY0130,
/// [`QUOTA_CODE`]): under [`RECURSION_STACK_RESERVE`] of stack left
/// (CL's REFUSE-PAST-RECURSION-STACK's name), or at the host's depth bound
/// (xdm::host::recursion_bound).
pub const RECURSION_STACK: &str = "recursion-stack";
pub const RECURSION_DEPTH: &str = "recursion-depth";

/// THE RECURSION BOUND (cl plan-0627, decision 1057; cl plan-0619 F7): how
/// deep this evaluation's calls are, against the limits read once, at its
/// first call — the host's depth bound (none natively, the page's on
/// wasm32-unknown-unknown) and the stack's floor, [`RECURSION_STACK_RESERVE`]
/// above the thread's lowest address (xdm::host::stack_low). Entered at
/// every door a recursion without end passes ([`Dyn::descend`]): a
/// template's body and the built-in rule (xslt::exec), a declared function
/// or an xsl:function (xqeval::call_body), a function item (call_inline).
/// Until cl plan-0627 none was, and a 10,000-deep template recursion
/// (xsltmark dbtail) aborted the process on an 8 MB thread.
///
/// The technique: spec:doc-rust-deep-input#recursion-bound (implements) “A recursion that will not end is an error”.
#[derive(Default)]
pub struct Recursion {
    depth: Cell<usize>,
    /// (the depth bound, usize::MAX none; the stack's floor, 0 none), once read
    limits: Cell<Option<(usize, usize)>>,
}

/// One level of [`Recursion`], left when dropped.
pub struct Descent<'r>(&'r Cell<usize>);

impl Drop for Descent<'_> {
    fn drop(&mut self) {
        self.0.set(self.0.get() - 1);
    }
}

impl Recursion {
    /// As deep as OUTER is, under its limits: the context of an evaluation
    /// OUTER's runs (cl plan-0725: fn:transform's too, whose depth began at 0).
    #[cfg(feature = "xslt")]
    pub(crate) fn enter_from(&self, outer: &Recursion) {
        self.depth.set(outer.depth.get());
        self.limits.set(outer.limits.get());
    }

    #[cold]
    #[inline(never)]
    fn read_limits(&self) -> (usize, usize) {
        let bound = xdm::host::recursion_bound().unwrap_or(usize::MAX);
        let floor = xdm::host::stack_low().map_or(0, |low| low.saturating_add(RECURSION_STACK_RESERVE));
        self.limits.set(Some((bound, floor)));
        (bound, floor)
    }

    #[cold]
    #[inline(never)]
    fn refuse(&self, depth: usize, bound: usize, what: String) -> XdmError {
        if depth >= bound {
            XdmError::new(QUOTA_CODE, format!("{RECURSION_DEPTH}: {what} not applied: {depth} calls deep, at the host's bound of {bound}, an implementation limit"))
        } else {
            XdmError::new(QUOTA_CODE, format!("{RECURSION_STACK}: {what} not applied: under {RECURSION_STACK_RESERVE} bytes of stack left, {depth} calls deep, an implementation limit"))
        }
    }
}

/// One evaluation's meter: the steps it has taken against its [`Quota`].
/// Unarmed (the default) it counts down from u64::MAX and never checks
/// anything. A tick is a decrement, the stack pointer against the stack's
/// floor (0 where no stack limit is set) and a branch; every
/// [`CHECK_EVERY`] steps (or when the step budget's window is spent) the
/// slow path checks the deadline and the heap. The stack is checked at
/// every step since one step's frames can be large (a debug build's). Once a limit is reached the meter REFUSES EVERY LATER STEP,
/// so no try/catch outlives the refusal.
///
/// Armed with a memory ceiling, the meter also HOLDS it on its thread
/// (xdm::metered::hold) until it is re-armed or dropped, so a builtin
/// about to allocate in proportion to its input asks first ([`Meter::ask`],
/// or xdm::metered::ask inside xdm's loops) and is refused by name (cl
/// plan-0458, decision 735) — one step can no longer pass the ceiling
/// between two reads. An inner evaluation's ceiling never loosens the
/// outer one's, and the outer one's is restored when the inner meter is
/// dropped.
///
/// Armed with a deadline, the meter likewise HOLDS it on its thread
/// (xdm::metered::hold_deadline), so a long builtin's loop reads the clock
/// every xdm::metered::DUE_EVERY iterations and is refused by name (cl
/// plan-0469, decision 752) — one call can no longer run past the
/// deadline to its end between two of the meter's reads.
pub struct Meter {
    next: Cell<u64>,
    window: Cell<u64>,
    used: Cell<u64>,
    quota: Cell<Quota>,
    until: Cell<Option<xdm::host::Moment>>,
    heap_base: Cell<isize>,
    stack_top: Cell<usize>,
    floor: Cell<usize>,
    tripped: Cell<Option<&'static str>>,
    /// The ceiling this meter replaced on its thread, while it holds one.
    prior: Cell<Option<Option<xdm::metered::Ceiling>>>,
    /// The deadline this meter replaced on its thread, while it holds one.
    prior_deadline: Cell<Option<Option<xdm::host::Moment>>>,
}

impl Default for Meter {
    fn default() -> Meter {
        Meter { next: Cell::new(u64::MAX), window: Cell::new(u64::MAX), used: Cell::new(0), quota: Cell::default(), until: Cell::new(None), heap_base: Cell::new(0), stack_top: Cell::new(0), floor: Cell::new(0), tripped: Cell::new(None), prior: Cell::new(None), prior_deadline: Cell::new(None) }
    }
}

impl Meter {
    /// Start metering under QUOTA, from here. A memory ceiling where
    /// xdm's counting allocator is not installed is refused (the quota's
    /// name and why), never left unenforced.
    pub fn arm(&self, quota: Quota) -> Result<(), String> {
        if quota.memory.is_some() && !xdm::metered::installed() {
            return Err(format!("{QUOTA_MEMORY}: a memory ceiling, and the program's allocator is not xdm::metered::Counting"));
        }
        let limited = quota != Quota::default();
        self.quota.set(quota);
        self.used.set(0);
        self.window.set(if limited { 0 } else { u64::MAX });
        self.next.set(if limited { 0 } else { u64::MAX });
        self.until.set(quota.deadline.map(|d| xdm::host::elapsed().after(d)));
        self.heap_base.set(xdm::metered::live());
        self.stack_top.set(match quota.stack {
            Some(StackLimit { top, .. }) if top != 0 => top,
            _ => stack_here(),
        });
        self.floor.set(quota.stack.map_or(0, |s| self.stack_top.get().saturating_sub(s.bytes)));
        self.tripped.set(None);
        self.release();
        if let Some(bytes) = quota.memory {
            let mine = xdm::metered::Ceiling { base: self.heap_base.get(), bytes };
            let tighter = match xdm::metered::held() {
                Some(outer) if outer.top() <= mine.top() => outer,
                _ => mine,
            };
            self.prior.set(Some(xdm::metered::hold(Some(tighter))));
        }
        if let Some(mine) = self.until.get() {
            let sooner = match xdm::metered::deadline_held() {
                Some(outer) if outer <= mine => outer,
                _ => mine,
            };
            self.prior_deadline.set(Some(xdm::metered::hold_deadline(Some(sooner))));
        }
        Ok(())
    }

    /// The ceiling and the deadline this meter held given back to the ones
    /// they replaced.
    fn release(&self) {
        if let Some(prior) = self.prior.take() {
            xdm::metered::hold(prior);
        }
        if let Some(prior) = self.prior_deadline.take() {
            xdm::metered::hold_deadline(prior);
        }
    }

    /// Is the evaluation held to a quota?
    pub fn armed(&self) -> bool {
        self.quota.get() != Quota::default()
    }

    /// Whether a ceiling is held on this thread, so an ask can be refused
    /// (an ask's size is worth computing).
    #[inline]
    pub fn asks(&self) -> bool {
        xdm::metered::held().is_some()
    }

    /// Ask for BYTES before allocating them, for WHAT (a builtin's name):
    /// [`xdm::metered::ask`], its refusal remembered.
    pub fn ask(&self, bytes: usize, what: &str) -> XdmResult<()> {
        self.noted(xdm::metered::ask(bytes, what))
    }

    /// R, its memory or deadline refusal (an ask's or a loop's read, from
    /// anywhere below) remembered, so every later step is refused too.
    pub fn noted<T>(&self, r: XdmResult<T>) -> XdmResult<T> {
        if let Err(e) = &r {
            if let (None, Some(q @ (QUOTA_MEMORY | QUOTA_DEADLINE))) = (self.tripped.get(), quota_of(e)) {
                self.tripped.set(Some(q));
                note_trip(q);
                self.window.set(0);
                self.next.set(0);
            }
        }
        r
    }

    /// One step: refused once a limit is reached.
    #[inline(always)]
    pub fn tick(&self) -> XdmResult<()> {
        let n = self.next.get();
        if n != 0 && stack_here() > self.floor.get() {
            self.next.set(n - 1);
            return Ok(());
        }
        self.check()
    }

    /// [`Meter::tick`] where a limit counts or is read by the step, and the
    /// question alone where none is (cl plan-0725): a tick at every
    /// instruction took an eighth of the depth the stack gives a template.
    #[inline(always)]
    pub fn step(&self) -> XdmResult<()> {
        if self.window.get() == u64::MAX {
            return Ok(());
        }
        self.stepped()
    }

    #[cold]
    #[inline(never)]
    fn stepped(&self) -> XdmResult<()> {
        self.tick()
    }

    /// The steps taken since arming.
    pub fn steps(&self) -> u64 {
        self.used.get() + (self.window.get() - self.next.get())
    }

    /// The quota a refusal named, once one has.
    pub fn tripped(&self) -> Option<&'static str> {
        self.tripped.get()
    }

    /// Refused, where a limit was reached and the refusal caught (cl
    /// plan-0725): a transformation asks at its end, since an xsl:catch may
    /// take no step. (A catch clause of XQuery's is an expression, and takes
    /// one.)
    pub fn refused(&self) -> XdmResult<()> {
        match self.tripped.get() {
            Some(quota) => Err(XdmError::new(QUOTA_CODE, format!("{quota}: the evaluation was refused, and is refused at every later step"))),
            None => Ok(()),
        }
    }

    /// What is left of the quota: none where none is armed.
    #[cfg(feature = "xslt")]
    pub(crate) fn left(&self) -> Quota {
        let q = self.quota.get();
        Quota {
            steps: q.steps.map(|b| b.saturating_sub(self.steps())),
            deadline: self.until.get().map(|at| at.since(xdm::host::elapsed())),
            memory: q.memory.map(|m| m.saturating_sub(xdm::metered::live().wrapping_sub(self.heap_base.get()).max(0) as u64)),
            stack: q.stack.map(|s| StackLimit { top: self.stack_top.get(), ..s }),
        }
    }

    /// INNER, the meter of an evaluation this one runs in a context of its
    /// own (fn:transform, a static expression), armed with what is left here;
    /// [`Meter::settle`] charges this one for it after. Until cl plan-0725 it
    /// was not armed, and a host's limit was passed by calling fn:transform.
    #[cfg(feature = "xslt")]
    pub(crate) fn lend(&self, inner: &Meter) -> XdmResult<()> {
        if !self.armed() {
            return Ok(());
        }
        inner.arm(self.left()).map_err(|m| XdmError::new(QUOTA_CODE, m))
    }

    /// The steps INNER took ([`Meter::lend`]) taken here, and its refusal
    /// this meter's: the next step checks.
    #[cfg(feature = "xslt")]
    pub(crate) fn settle(&self, inner: &Meter) {
        if !self.armed() {
            return;
        }
        self.used.set(self.steps().saturating_add(inner.steps()));
        self.window.set(0);
        self.next.set(0);
        if self.tripped.get().is_none() {
            self.tripped.set(inner.tripped.get());
        }
    }

    fn trip(&self, quota: &'static str, why: String) -> XdmResult<()> {
        self.tripped.set(Some(quota));
        note_trip(quota);
        self.window.set(0);
        self.next.set(0);
        Err(XdmError::new(QUOTA_CODE, format!("{quota}: {why}")))
    }

    #[cold]
    #[inline(never)]
    fn check(&self) -> XdmResult<()> {
        self.refused()?;
        let q = self.quota.get();
        if let Some(s) = q.stack {
            let depth = self.stack_top.get().saturating_sub(stack_here());
            if depth >= s.bytes {
                let at = self.steps();
                return self.trip(QUOTA_STACK, format!("{depth} bytes of stack, at the ceiling of {}, after {at} steps", s.bytes));
            }
        }
        if let n @ 1.. = self.next.get() {
            self.next.set(n - 1);
            return Ok(());
        }
        let used = self.used.get().saturating_add(self.window.get());
        self.used.set(used);
        if let Some(b) = q.steps {
            if used >= b {
                return self.trip(QUOTA_STEPS, format!("the step budget of {b} is spent"));
            }
        }
        if let (Some(at), Some(d)) = (self.until.get(), q.deadline) {
            if xdm::host::elapsed() >= at {
                return self.trip(QUOTA_DEADLINE, format!("the deadline of {} ms has passed, after {used} steps", d.as_millis()));
            }
        }
        if let Some(m) = q.memory {
            let held = xdm::metered::live().wrapping_sub(self.heap_base.get());
            if held > m as isize {
                return self.trip(QUOTA_MEMORY, format!("{held} bytes held, over the ceiling of {m}, after {used} steps"));
            }
        }
        let mut w = q.steps.map_or(u64::MAX, |b| b - used);
        if q.deadline.is_some() || q.memory.is_some() {
            w = w.min(CHECK_EVERY);
        }
        self.window.set(w);
        self.next.set(w - 1);
        Ok(())
    }
}

impl Drop for Meter {
    fn drop(&mut self) {
        self.release();
    }
}

/// The dynamic context of one evaluation (one QT3 case: its expression,
/// params and assertions share it).
pub struct Dyn<'d> {
    /// External variables by name (`local` or `Q{uri}local`).
    pub globals: RefCell<HashMap<String, Seq<'d>>>,
    pub closures: RefCell<Vec<Closure>>,
    /// The trees parsed for this evaluation, alive as long as it is.
    pub arena: Option<&'d TreeArena>,
    pub docs: Option<&'d dyn DocSource>,
    /// URI → the document already loaded for it (fn:doc is stable).
    pub loaded: RefCell<HashMap<String, &'d Document>>,
    /// The static base URI (fn:static-base-uri, fn:resolve-uri, fn:doc).
    pub base: RefCell<Option<String>>,
    /// The environment's namespace declarations beyond the predeclared
    /// prefixes ("" the default element namespace): what a cast to xs:QName
    /// reads a prefix in.
    pub namespaces: RefCell<Vec<(String, String)>>,
    /// The environment's decimal formats: (expanded name `Q{uri}local`, or
    /// None for the unnamed one, the format).
    pub decimal_formats: RefCell<Vec<(Option<String>, crate::fmtnum::DecimalFormat)>>,
    /// The environment's collections: URI ("" the default) → its member
    /// files, None when a query defines it.
    pub collections: RefCell<Vec<(String, Option<Vec<String>>)>>,
    /// The default collation's URI, None the codepoint collation.
    pub default_collation: RefCell<Option<String>>,
    /// XML 1.1's characters rather than 1.0's (fn:codepoints-to-string):
    /// what the case's xml-version dependency chose (plan-0021).
    pub xml11: Cell<bool>,
    /// The dynamic context's default language (fn:default-language, F&O
    /// 3.1 §15.8), None the implementation's, `en': what the case's
    /// default-language dependency chose (cl plan-0154, plan-0220; cl
    /// plan-0234).
    pub default_language: RefCell<Option<String>>,
    /// The dynamic context's environment variables (fn:environment-variable,
    /// fn:available-environment-variables, F&O 3.1 §14.6.9), name and value in
    /// the order given: the run's, which the CL driver binds for every case
    /// and the export's header carries (cl plan-0231, decision 375; read
    /// since cl plan-0249). Empty, none exposed.
    pub environment_variables: RefCell<Vec<(String, String)>>,
    /// A 4.0 static context's evaluation (plan-0099 S3): the declared
    /// signatures a call converts by and a function item is typed by are
    /// F&O 4.0's (funcs::declared_signature), and function coercion refuses
    /// a substantively disjoint function (plan-0099 S4).
    pub xp40: Cell<bool>,
    /// The URIs the environment's sources and resources declare, as
    /// written: a retrieval matches one of these before resolving it, as
    /// the CL driver's URI map is keyed (src/fn/uri-schemes.lisp
    /// %OVERRIDE-KEY: `mildred.json' as written, then resolved).
    pub declared: RefCell<Vec<String>>,
    /// What the case's literal URIs read under the virtual root (version
    /// 3's `reads`): a file, a directory's files, or no file of the corpus.
    pub reads: RefCell<Vec<crate::ir::Read>>,
    /// An XQuery module's declared functions (plan-0032), in the order
    /// StaticContext::functions numbers them.
    pub user: RefCell<Arc<Vec<crate::xqeval::UserFn>>>,
    /// An XQuery module's declared variables not yet evaluated, by name:
    /// each evaluated when first read (XQuery 3.1 §4.16), in the focus of
    /// `context_item`; one read while its own value is being computed is
    /// XQDY0054.
    pub pending: RefCell<HashMap<String, Arc<(Expr, Option<SeqType>)>>>,
    pub computing: RefCell<Vec<String>>,
    pub context_item: RefCell<Option<Item<'d>>>,
    /// The case's library modules: (target namespace, corpus path), as its
    /// <module uri file> declare them (plan-0034: fn:load-xquery-module
    /// looks here after its location hints).
    pub module_table: RefCell<Vec<(String, String)>>,
    /// The contexts of the packages loaded — library modules
    /// fn:load-xquery-module loaded, stylesheets fn:transform ran — by
    /// index; `active_package` the one in (None the caller's own).
    pub package_states: RefCell<Vec<Rc<PackageState<'d>>>>,
    pub active_package: Cell<Option<usize>>,
    /// fn:error's third argument, beside the code and description it was
    /// raised with (XdmError carries no value): what a catch clause's
    /// $err:value reads (plan-0034 S2).
    pub error_value: RefCell<Option<(String, String, Seq<'d>)>>,
    /// A stylesheet function's call in tail position, its arguments
    /// evaluated (cl plan-0729 H1): set by the call's form as the last thing
    /// its body does, taken by the loop that ran the body
    /// ([`crate::xqeval::call_body`]), which runs the callee in the caller's
    /// frame's place: a chain of tail calls takes one level of the
    /// recursion, not one a call.
    pub tail: RefCell<Option<(Arc<crate::plan::InlineFn>, Vec<Seq<'d>>)>>,
    /// What fn:transform calls (plan-0039 S2): the host's XSLT processor,
    /// a hook rather than a dependency, so this crate needs no compiler
    /// to run XPath and XQuery. None: fn:transform is not yet.
    pub transformer: Cell<Option<&'static dyn Transformer>>,
    /// The XSLT processor's dynamic state while a stylesheet runs
    /// (plan-0039): the stylesheet, current(), the current group, the
    /// template rule in force, tunnel parameters.
    #[cfg(feature = "xslt")]
    pub xsl: crate::xslt::State<'d>,
    /// The evaluation's meter against the host's [`Quota`] (cl plan-0445),
    /// unarmed unless the host arms it.
    pub meter: Meter,
    /// The recursion's depth and limits (cl plan-0627), always armed.
    pub recursion: Recursion,
    /// cl plan-0517: the pending update list of an updating evaluation
    /// (XQUF 3.0 §2.1) — the primitives its replace value of node
    /// expressions added, in evaluation order, none applied; None outside
    /// one, where an updating expression is refused by name
    /// ([`crate::update`]).
    pub updates: RefCell<Option<Vec<crate::update::Pending<'d>>>>,
    /// cl plan-0534: where a host or a harness watches them, each copy
    /// modify's list as its modify clause applied it, in order — the
    /// host's digest its bases are named by, and the traces
    /// ([`crate::update::copy_modify`]); None, the default, records none.
    #[allow(clippy::type_complexity)]
    pub copy_lists: RefCell<Option<(fn(&[u8]) -> String, Vec<crate::update::ListTrace>)>>,
    /// The equality joins' indexes built in this evaluation (cl plan-0645).
    pub joins: RefCell<crate::eval::Joins<'d>>,
    /// The query's hold on the clock: the first dynamic context live on its
    /// thread resets the pin (cl plan-0536, decision 935).
    pub clock: xdm::rt::QueryClock,
    /// The arenas of the contexts this one is a scope of ([`Dyn::scope`]),
    /// whose trees its values may be nodes of.
    #[cfg(feature = "xslt")]
    pub(crate) arenas: RefCell<Vec<&'d TreeArena>>,
}

/// The processor fn:transform calls unless the host sets another: the
/// runtime XSLT compiler when the `xslt' feature is on (plan-0039 S4).
pub fn default_transformer() -> Option<&'static dyn Transformer> {
    #[cfg(feature = "xslt")]
    return Some(&crate::xslt::transform::RUNTIME);
    #[cfg(not(feature = "xslt"))]
    None
}

/// An XSLT processor fn:transform hands its options map to (F&O 3.1
/// §16.3.2): the runtime compiler behind the `xslt' feature (plan-0039),
/// or any host's.
pub trait Transformer: Sync {
    /// fn:transform($options) in the caller's context CX: the result map.
    fn transform<'d>(&self, options: &[Item<'d>], cx: &Cx<'_, 'd>) -> XdmResult<Seq<'d>>;
}

/// What a package's code sees that the caller's does not: a library
/// module's (F&O 3.1 §16.3.1: `The static and dynamic context of the
/// library module are established according to the rules in Section C
/// Context Components'), or a stylesheet's fn:transform runs (F&O 3.1
/// §16.3.2, plan-0039): its declared functions and variables, its context
/// item, namespaces, decimal formats, default collation, base URI.
/// Swapped with the [`Dyn`]'s own fields while its code runs (plan-0039
/// S2 generalized plan-0034's ModuleState to any package).
#[derive(Default)]
pub struct PackageState<'d> {
    pub user: RefCell<Arc<Vec<crate::xqeval::UserFn>>>,
    pub globals: RefCell<HashMap<String, Seq<'d>>>,
    pub pending: RefCell<HashMap<String, Arc<(Expr, Option<SeqType>)>>>,
    pub computing: RefCell<Vec<String>>,
    pub context_item: RefCell<Option<Item<'d>>>,
    pub namespaces: RefCell<Vec<(String, String)>>,
    pub decimal_formats: RefCell<Vec<(Option<String>, crate::fmtnum::DecimalFormat)>>,
    pub default_collation: RefCell<Option<String>>,
    pub base: RefCell<Option<String>>,
}

impl<'d> PackageState<'d> {
    /// This state and D's module fields exchanged.
    pub fn swap(&self, d: &Dyn<'d>) {
        self.user.swap(&d.user);
        self.globals.swap(&d.globals);
        self.pending.swap(&d.pending);
        self.computing.swap(&d.computing);
        self.context_item.swap(&d.context_item);
        self.namespaces.swap(&d.namespaces);
        self.decimal_formats.swap(&d.decimal_formats);
        self.default_collation.swap(&d.default_collation);
        self.base.swap(&d.base);
    }

    /// D's module fields, copied.
    pub fn snapshot(d: &Dyn<'d>) -> PackageState<'d> {
        PackageState {
            user: RefCell::new(Arc::clone(&d.user.borrow())),
            globals: RefCell::new(d.globals.borrow().clone()),
            pending: RefCell::new(d.pending.borrow().clone()),
            computing: RefCell::default(),
            context_item: RefCell::new(d.context_item.borrow().clone()),
            namespaces: RefCell::new(d.namespaces.borrow().clone()),
            decimal_formats: RefCell::new(d.decimal_formats.borrow().clone()),
            default_collation: RefCell::new(d.default_collation.borrow().clone()),
            base: RefCell::new(d.base.borrow().clone()),
        }
    }

    fn copy(&self) -> PackageState<'d> {
        PackageState {
            user: RefCell::new(Arc::clone(&self.user.borrow())),
            globals: RefCell::new(self.globals.borrow().clone()),
            pending: RefCell::new(self.pending.borrow().clone()),
            computing: RefCell::default(),
            context_item: RefCell::new(self.context_item.borrow().clone()),
            namespaces: RefCell::new(self.namespaces.borrow().clone()),
            decimal_formats: RefCell::new(self.decimal_formats.borrow().clone()),
            default_collation: RefCell::new(self.default_collation.borrow().clone()),
            base: RefCell::new(self.base.borrow().clone()),
        }
    }
}

impl<'d> Dyn<'d> {
    /// A context with nothing in it: no external variables, no documents.
    pub fn empty() -> Dyn<'d> {
        Dyn { globals: RefCell::default(), closures: RefCell::default(), arena: None, docs: None, loaded: RefCell::default(), base: RefCell::default(), namespaces: RefCell::default(), decimal_formats: RefCell::default(), collections: RefCell::default(), default_collation: RefCell::default(), xml11: Cell::default(), default_language: RefCell::default(), environment_variables: RefCell::default(), xp40: Cell::default(), declared: RefCell::default(), reads: RefCell::default(), user: RefCell::default(), pending: RefCell::default(), computing: RefCell::default(), context_item: RefCell::default(), module_table: RefCell::default(), package_states: RefCell::default(), active_package: Cell::default(), error_value: RefCell::default(), tail: RefCell::default(), transformer: Cell::new(default_transformer()), #[cfg(feature = "xslt")] xsl: Default::default(), meter: Meter::default(), recursion: Recursion::default(), updates: RefCell::default(), copy_lists: RefCell::default(), joins: RefCell::default(), clock: xdm::rt::QueryClock::enter(), #[cfg(feature = "xslt")] arenas: RefCell::default() }
    }

    /// A context for a part of this evaluation whose trees are let go at its
    /// end (cl plan-0699, crate::xslt::streamed): its trees in ARENA, its
    /// values this one's, its state a copy. What it evaluates of the global
    /// variables, and the results it writes, [`Dyn::unscope`] brings back.
    #[cfg(feature = "xslt")]
    pub(crate) fn scope<'s>(&self, arena: &'s TreeArena) -> Dyn<'s>
    where
        'd: 's,
    {
        let mut x: Dyn<'s> = Dyn::empty();
        x.arena = Some(arena);
        x.docs = self.docs;
        *x.globals.borrow_mut() = self.globals.borrow().clone();
        *x.closures.borrow_mut() = self.closures.borrow().clone();
        *x.loaded.borrow_mut() = self.loaded.borrow().clone();
        *x.base.borrow_mut() = self.base.borrow().clone();
        *x.namespaces.borrow_mut() = self.namespaces.borrow().clone();
        *x.decimal_formats.borrow_mut() = self.decimal_formats.borrow().clone();
        *x.collections.borrow_mut() = self.collections.borrow().clone();
        *x.default_collation.borrow_mut() = self.default_collation.borrow().clone();
        x.xml11.set(self.xml11.get());
        *x.default_language.borrow_mut() = self.default_language.borrow().clone();
        *x.environment_variables.borrow_mut() = self.environment_variables.borrow().clone();
        x.xp40.set(self.xp40.get());
        *x.declared.borrow_mut() = self.declared.borrow().clone();
        *x.reads.borrow_mut() = self.reads.borrow().clone();
        *x.user.borrow_mut() = Arc::clone(&self.user.borrow());
        *x.pending.borrow_mut() = self.pending.borrow().clone();
        *x.computing.borrow_mut() = self.computing.borrow().clone();
        *x.context_item.borrow_mut() = self.context_item.borrow().clone();
        *x.module_table.borrow_mut() = self.module_table.borrow().clone();
        x.transformer.set(self.transformer.get());
        x.recursion.enter_from(&self.recursion);
        x.arenas.borrow_mut().extend(self.arenas.borrow().iter().copied().chain(self.arena));
        let (a, b) = (&self.xsl, &x.xsl);
        *b.sheet.borrow_mut() = a.sheet.borrow().clone();
        *b.current.borrow_mut() = a.current.borrow().clone();
        *b.group.borrow_mut() = a.group.borrow().clone().map(|g| g as std::rc::Rc<(Seq<'s>, Seq<'s>)>);
        *b.merge.borrow_mut() = a.merge.borrow().clone();
        *b.rule.borrow_mut() = a.rule.borrow().clone();
        b.mode.set(a.mode.get());
        *b.tunnel.borrow_mut() = a.tunnel.borrow().clone();
        *b.output.borrow_mut() = a.output.borrow().clone();
        b.secondary_depth.set(a.secondary_depth.get());
        *b.hrefs.borrow_mut() = a.hrefs.borrow().clone();
        b.evaluate_enabled.set(a.evaluate_enabled.get());
        b.browser_profile.set(a.browser_profile.get());
        b.method_by_default.set(a.method_by_default.get());
        *b.documents.borrow_mut() = a.documents.borrow().clone();
        *b.parts.borrow_mut() = a.parts.borrow().clone();
        *b.completed.borrow_mut() = a.completed.borrow().clone();
        *b.messages.borrow_mut() = a.messages.borrow().clone();
        *b.carried.borrow_mut() = a.carried.borrow().clone();
        x.xsl.streamed = std::rc::Rc::clone(&a.streamed);
        x.xsl.scope_bytes.0.set(a.scope_bytes.0.get());
        x.xsl.shapes = a.shapes.clone();
        x.xsl.moving = a.moving.clone();
        x
    }

    /// The end of the scope X over ARENA.
    #[cfg(feature = "xslt")]
    pub(crate) fn unscope(&self, x: &Dyn<'_>, arena: &TreeArena) -> XdmResult<()> {
        // a function made in the scope keeps its number
        *self.closures.borrow_mut() = x.closures.borrow().clone();
        for (n, v) in x.globals.borrow().iter() {
            if !self.globals.borrow().contains_key(n) && self.pending.borrow().contains_key(n) {
                let v = crate::xslt::streamed::leave(v, arena, self)?;
                self.globals.borrow_mut().insert(n.clone(), v);
                self.pending.borrow_mut().remove(n);
            }
        }
        let kept = |doc: &Document| -> Option<&'d Document> { Some(self.arena?.alloc(arena.rc(doc)?)) };
        for (from, to) in [(&x.loaded, &self.loaded), (&x.xsl.documents, &self.xsl.documents)] {
            for (uri, doc) in from.borrow().iter() {
                let known = to.borrow().contains_key(uri);
                if let (false, Some(d)) = (known, kept(doc)) {
                    to.borrow_mut().insert(uri.clone(), d);
                }
            }
        }
        let (a, b) = (&self.xsl, &x.xsl);
        *a.output.borrow_mut() = b.output.borrow().clone();
        *a.hrefs.borrow_mut() = b.hrefs.borrow().clone();
        a.method_by_default.set(b.method_by_default.get());
        a.secondary.borrow_mut().append(&mut b.secondary.borrow_mut());
        if let Some(deferred) = b.deferred.borrow_mut().take() {
            *a.deferred.borrow_mut() = Some(deferred);
        }
        Ok(())
    }

    /// The document at PTR, where one of this context's arenas, or of those
    /// it is a scope of, holds it.
    #[cfg(feature = "xslt")]
    pub(crate) fn home(&self, ptr: *const Document) -> Option<&'d Document> {
        self.arena.and_then(|a| a.find(ptr)).or_else(|| self.arenas.borrow().iter().find_map(|a| a.find(ptr)))
    }

    /// One level deeper in the evaluation's [`Recursion`], WHAT the call
    /// about to be made (for the refusal's text): refused XPDY0130 (XPath
    /// 3.1 §2.3.1, `an implementation-dependent limit has been exceeded')
    /// at the host's depth bound or under [`RECURSION_STACK_RESERVE`] of
    /// stack — a dynamic error, so xsl:try and try/catch catch it, the stack
    /// unwound by then (cl plan-0627, as the CL engine's recursion-stack
    /// refusal, cl plan-0596). Hold the [`Descent`] across the call.
    #[inline]
    pub fn descend(&self, what: impl FnOnce() -> String) -> XdmResult<Descent<'_>> {
        self.meter.step()?;
        let r = &self.recursion;
        let (bound, floor) = match r.limits.get() {
            Some(l) => l,
            None => r.read_limits(),
        };
        let depth = r.depth.get();
        if depth >= bound || stack_here() < floor {
            return Err(r.refuse(depth, bound, what()));
        }
        r.depth.set(depth + 1);
        Ok(Descent(&r.depth))
    }

    pub fn global(&self, name: &str) -> XdmResult<Seq<'d>> {
        if let Some(v) = self.globals.borrow().get(name) {
            return Ok(v.clone());
        }
        let Some(decl) = self.pending.borrow().get(name).cloned() else {
            return Err(XdmError::new("XPDY0002", format!("the variable ${name} has no value")));
        };
        if self.computing.borrow().iter().any(|n| n == name) {
            // a circularity is XSLT's XTDE0640 in a stylesheet (XSLT 3.0
            // §9.11; cl plan-0666), XQuery's XQDY0054 elsewhere
            #[cfg(feature = "xslt")]
            let code = if self.xsl.sheet.borrow().is_some() { "XTDE0640" } else { "XQDY0054" };
            #[cfg(not(feature = "xslt"))]
            let code = "XQDY0054";
            return Err(XdmError::new(code, format!("the variable ${name} depends on itself")));
        }
        self.computing.borrow_mut().push(name.to_string());
        let frame = Frame::new(self);
        let focus = match self.context_item.borrow().clone() {
            Some(i) => Focus { item: Some(i), position: 1, size: 1 },
            None => Focus::absent(),
        };
        let r = decl.0.eval(&Cx::new(focus, &frame));
        self.computing.borrow_mut().retain(|n| n != name);
        let v = r?;
        if let Some(t) = &decl.1 {
            if !t.matches_in(&v, Some(self)) {
                return Err(XdmError::new("XPTY0004", format!("the variable ${name} does not match its declared type")));
            }
        }
        self.pending.borrow_mut().remove(name);
        self.globals.borrow_mut().insert(name.to_string(), v.clone());
        Ok(v)
    }

    pub fn register(&self, c: Closure) -> u32 {
        // an inline function made in a loaded package's code runs in it
        let c = match (c, self.active_package.get()) {
            (Closure::Inline(f), Some(state)) => Closure::Package { state, f },
            (c, _) => c,
        };
        let mut cs = self.closures.borrow_mut();
        cs.push(c);
        CLOSURE_BASE + (cs.len() - 1) as u32
    }

    /// F in the context of the loaded package STATE: its fields swapped in
    /// (a copy, so a call inside a call of the same package sees its own),
    /// and the caller's back after, whatever F answers.
    pub fn in_package<T>(&self, state: usize, f: impl FnOnce() -> T) -> T {
        if self.active_package.get() == Some(state) {
            return f();
        }
        let st = self.package_states.borrow()[state].copy();
        st.swap(self);
        let was = self.active_package.replace(Some(state));
        let r = f();
        st.swap(self);
        self.active_package.set(was);
        r
    }

    /// The document at URI (already absolute), parsed once into the arena;
    /// None when no file of the export answers to it.
    pub fn document(&self, uri: &str) -> XdmResult<Option<&'d Document>> {
        if let Some(d) = self.loaded.borrow().get(uri) {
            return Ok(Some(d));
        }
        let Some(docs) = self.docs else { return Ok(None) };
        let Some(path) = docs.path_of(uri) else { return Ok(None) };
        self.document_at(uri, &path)
    }

    /// The file at PATH under the corpus, loaded as the document at URI.
    pub fn document_at(&self, uri: &str, path: &str) -> XdmResult<Option<&'d Document>> {
        if let Some(d) = self.loaded.borrow().get(uri) {
            return Ok(Some(d));
        }
        let (Some(arena), Some(docs)) = (self.arena, self.docs) else { return Ok(None) };
        let Some(bytes) = docs.bytes(path) else { return Ok(None) };
        let text = decode_text(bytes).ok_or_else(|| XdmError::new("FODC0002", format!("{uri} is not UTF-8 or UTF-16 text")))?;
        let doc = xdm::dtd::with_loader(&|u| docs.entity(u), || Document::parse_at(&text, uri)).map_err(|e| unless_quota(e, |e| XdmError::new("FODC0002", format!("{uri}: {e}"))))?;
        // a document has one element and no text beside it: the kernel's
        // reader accepts text alone (fn-doc-available-8's XQuery module,
        // which fn:doc must refuse: FODC0002, F&O 3.1 §14.6.1)
        let top = doc.root_ref();
        if top.children().filter(|c| c.kind() == xdm::NodeKind::Element).count() != 1
            || top.children().any(|c| c.kind() == xdm::NodeKind::Text && !c.string_value().trim().is_empty())
        {
            return Err(XdmError::new("FODC0002", format!("{uri} is not a well-formed document")));
        }
        let d: &'d Document = arena.alloc(doc);
        // a stylesheet's xsl:strip-space applies to every document it reads
        // (XSLT 3.0 §4.3: fn:doc, fn:document, xsl:source-document)
        #[cfg(feature = "xslt")]
        let d = match self.xsl.sheet.borrow().as_ref() {
            Some(s) => crate::xslt::transform::strip(s, d, self),
            None => d,
        };
        self.loaded.borrow_mut().insert(uri.to_string(), d);
        Ok(Some(d))
    }
}

/// A file's bytes as text: UTF-8 (a byte order mark dropped), or UTF-16 by
/// its byte order mark.
pub fn decode_text(b: &[u8]) -> Option<String> {
    if let Some(rest) = b.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        return String::from_utf8(rest.to_vec()).ok();
    }
    let utf16 = |rest: &[u8], be: bool| -> Option<String> {
        if rest.len() % 2 != 0 {
            return None;
        }
        let units: Vec<u16> = rest.chunks(2).map(|c| if be { u16::from_be_bytes([c[0], c[1]]) } else { u16::from_le_bytes([c[0], c[1]]) }).collect();
        String::from_utf16(&units).ok()
    };
    if let Some(rest) = b.strip_prefix(&[0xFE, 0xFF]) {
        return utf16(rest, true);
    }
    if let Some(rest) = b.strip_prefix(&[0xFF, 0xFE]) {
        return utf16(rest, false);
    }
    String::from_utf8(b.to_vec()).ok()
}

/// One function body's variables: the bindings open in it, innermost last,
/// and the values its function item captured.
///
/// The technique: spec:doc-rust-plans#slots (implements) “Variables are slots”.
pub struct Frame<'a, 'd> {
    pub locals: RefCell<Vec<Seq<'d>>>,
    pub captured: &'a [Seq<'d>],
    pub dynx: &'a Dyn<'d>,
}

impl<'a, 'd> Frame<'a, 'd> {
    pub fn new(dynx: &'a Dyn<'d>) -> Frame<'a, 'd> {
        Frame { locals: RefCell::default(), captured: &[], dynx }
    }
}

/// The focus and the frame an expression is evaluated in.
pub struct Cx<'a, 'd> {
    pub focus: Focus<'d>,
    pub frame: &'a Frame<'a, 'd>,
}

impl<'a, 'd> Cx<'a, 'd> {
    pub fn new(focus: Focus<'d>, frame: &'a Frame<'a, 'd>) -> Cx<'a, 'd> {
        Cx { focus, frame }
    }

    /// The same variables, another focus (a predicate, a simple map's right
    /// side, a path's next step).
    pub fn with_focus(&self, focus: Focus<'d>) -> Cx<'a, 'd> {
        Cx { focus, frame: self.frame }
    }

    pub fn dynx(&self) -> &'a Dyn<'d> {
        self.frame.dynx
    }

    /// F over the statically known namespaces: the predeclared prefixes and
    /// the environment's.
    pub fn static_ns<R>(&self, f: impl FnOnce(&rt::StaticNs<'_>) -> R) -> R {
        let extra = self.dynx().namespaces.borrow();
        if extra.is_empty() {
            return f(&crate::funcs::STATIC_NS);
        }
        let default_element = extra.iter().find(|(p, _)| p.is_empty()).map(|(_, u)| u.as_str()).filter(|u| !u.is_empty());
        let mut bindings = extra.iter().filter(|(p, _)| !p.is_empty()).map(|(p, u)| (p.as_str(), u.as_str())).chain(crate::funcs::STATIC_NS.bindings.iter().copied());
        // on the stack when they fit (cl plan-0600): this is asked at every
        // general comparison and cast, and a stylesheet always has namespaces
        // (XT-Speedo's xsltmark-dbonerow: a vector each, 28% of its bytes)
        const ON_STACK: usize = 24;
        let mut held = [("", ""); ON_STACK];
        let mut n = 0;
        for b in bindings.by_ref().take(ON_STACK) {
            held[n] = b;
            n += 1;
        }
        let more: Vec<(&str, &str)> = bindings.collect();
        if more.is_empty() {
            return f(&rt::StaticNs { bindings: &held[..n], default_element });
        }
        let all: Vec<(&str, &str)> = held.iter().copied().chain(more).collect();
        f(&rt::StaticNs { bindings: &all, default_element })
    }

    pub fn local(&self, i: usize) -> Seq<'d> {
        self.frame.locals.borrow()[i].clone()
    }

    /// Evaluate BODY with VALUE bound as the next local, popped after
    /// whatever BODY answers.
    pub fn bind<T>(&self, value: Seq<'d>, body: impl FnOnce() -> T) -> T {
        let depth = self.frame.locals.borrow().len();
        self.frame.locals.borrow_mut().push(value);
        let r = body();
        self.frame.locals.borrow_mut().truncate(depth);
        r
    }
}

/// A function item's type (XPath 3.1 §2.5.6.2): a named function's
/// declared signature (the variadic rule's, at the reference's arity), an
/// inline function's declared types (item()* where none), a partial
/// application's target with the fixed parameters taken out; None for a
/// closure the context does not hold.
pub fn signature<'d>(f: &FnItem<'d>, d: Option<&Dyn<'d>>) -> Option<crate::types::FnSig> {
    use crate::types::{from_generated, FnSig, SeqType};
    if f.id < CLOSURE_BASE {
        let id = f.id as usize;
        let xp40 = d.is_some_and(|d| d.xp40.get());
        if let Some(sig) = crate::funcs::item_signature(id, xp40) {
            if sig.params.len() >= f.arity {
                return Some(FnSig { params: sig.params[..f.arity].iter().map(from_generated).collect(), result: from_generated(&sig.result) });
            }
        }
        let (ns, local) = crate::funcs::id_name(id)?;
        // a constructor function: function(xs:anyAtomicType?) as xs:T?
        if ns == crate::types::XS_NS {
            let target = xdm_generated::atomic_types::atomic_type(local).map(|t| t.name).unwrap_or(if local == "error" { "error" } else { "numeric" });
            let opt = |t| SeqType { item: Some(crate::types::ItemT::Atomic(t)), occ: crate::types::Occ::Opt };
            return Some(FnSig { params: vec![opt("anyAtomicType")], result: opt(target) });
        }
        if let Some(v) = crate::funcs::variadic_signature(id, xp40) {
            return Some(FnSig { params: vec![from_generated(&v.param); f.arity], result: from_generated(&v.result) });
        }
        return Some(FnSig { params: vec![SeqType::any(); f.arity], result: SeqType::any() });
    }
    let d = d?;
    let closures = d.closures.borrow();
    match closures.get((f.id - CLOSURE_BASE) as usize)? {
        Closure::Inline(body) | Closure::Package { f: body, .. } => Some(FnSig {
            params: body.params.iter().map(|(_, t)| t.clone().unwrap_or_else(SeqType::any)).collect(),
            result: body.result.clone().unwrap_or_else(SeqType::any),
        }),
        // function() as map(xs:string, item()) (F&O 3.1's record of it);
        // the parameters, next's and permute's, their record rows'
        Closure::RngNext(_) => Some(FnSig {
            params: record_field_parameters(RNG_RECORD, "next")?.to_vec(),
            result: SeqType {
                item: Some(crate::types::ItemT::Map(Some(Box::new((
                    crate::types::ItemT::Atomic("string"),
                    SeqType { item: Some(crate::types::ItemT::AnyItem), occ: crate::types::Occ::One },
                ))))),
                occ: crate::types::Occ::One,
            },
        }),
        Closure::RngPermute(_) => Some(FnSig { params: record_field_parameters(RNG_RECORD, "permute")?.to_vec(), result: SeqType::any() }),
        // fn() as schema-type-record?, fn($v as xs:anyAtomicType) as
        // xs:boolean, fn($v as xs:anyAtomicType?) as xs:anyAtomicType*
        Closure::SchemaType(_) => Some(FnSig { params: Vec::new(), result: SeqType { item: Some(crate::types::ItemT::Map(None)), occ: crate::types::Occ::Opt } }),
        Closure::SchemaMatches(_) => Some(FnSig {
            params: record_field_parameters(SCHEMA_TYPE_RECORD, "matches")?.to_vec(),
            result: SeqType { item: Some(crate::types::ItemT::Atomic("boolean")), occ: crate::types::Occ::One },
        }),
        Closure::SchemaConstructor(_) => Some(FnSig {
            params: record_field_parameters(SCHEMA_TYPE_RECORD, "constructor")?.to_vec(),
            result: SeqType { item: Some(crate::types::ItemT::Atomic("anyAtomicType")), occ: crate::types::Occ::Star },
        }),
        // fn($count as xs:nonNegativeInteger) as xs:double*
        Closure::RngTake(_) => Some(FnSig {
            params: record_field_parameters(RNG_RECORD, "take")?.to_vec(),
            result: SeqType { item: Some(crate::types::ItemT::Atomic("double")), occ: crate::types::Occ::Star },
        }),
        Closure::Partial { pattern } => {
            let pattern = pattern.clone();
            drop(closures);
            let target = f.captured.first()?.first()?;
            let full = match target {
                Item::Function(t) => signature(t, Some(d))?,
                _ => return Some(FnSig { params: vec![SeqType::any(); f.arity], result: SeqType::any() }),
            };
            Some(FnSig { params: full.params.into_iter().zip(&pattern).filter(|(_, hole)| **hole).map(|(p, _)| p).collect(), result: full.result })
        }
    }
}

/// cl plan-0573: is ITEM an updating function (XQUF 3.0 §2.3) — an inline
/// or declared function marked updating, fn:put#2 or #3, or a partial
/// application of one, which keeps its target's mark (CL's
/// %FUNCTION-ITEM-UPDATING-P)?
pub fn is_updating_item<'d>(item: &Item<'d>, cx: &Cx<'_, 'd>) -> bool {
    is_updating_in(item, Some(cx.dynx()))
}

/// [`is_updating_item`] by the dynamic context D that holds the
/// evaluation's closures; none without one (cl plan-0603: the matcher's).
pub fn is_updating_in<'d>(item: &Item<'d>, d: Option<&Dyn<'d>>) -> bool {
    let (Item::Function(fi), Some(d)) = (item, d) else { return false };
    if fi.id < CLOSURE_BASE {
        return false;
    }
    let closures = d.closures.borrow();
    match closures.get((fi.id - CLOSURE_BASE) as usize) {
        Some(Closure::Inline(f) | Closure::Package { f, .. }) => f.updating,
        Some(Closure::Partial { .. }) => {
            let target = fi.captured.first().and_then(|t| t.first()).cloned();
            drop(closures);
            target.is_some_and(|t| is_updating_in(&t, Some(d)))
        }
        _ => false,
    }
}

/// The arity a function item, map or array is called with.
pub fn arity_of(i: &Item<'_>) -> Option<usize> {
    match i {
        Item::Function(f) => Some(f.arity),
        Item::Map(_) | Item::Array(_) => Some(1),
        _ => None,
    }
}

/// Call the function item F with ARGS (XPath 3.1 §3.1.5.1, a dynamic
/// function call): the arity must match (XPTY0004), a map or an array is
/// its own lookup, a named function its body, an inline function its body
/// in a new frame over its captured values, a partial application its
/// target with the placeholders filled.
pub fn call_item<'d>(f: &Item<'d>, args: Vec<Seq<'d>>, cx: &Cx<'_, 'd>) -> XdmResult<Seq<'d>> {
    let want = arity_of(f).ok_or_else(|| XdmError::new("XPTY0004", "a dynamic call's target is not a function item"))?;
    if args.len() != want {
        return Err(XdmError::new("XPTY0004", format!("a function of arity {want} called with {} argument(s)", args.len())));
    }
    match f {
        // a map called as a function is map:get, an array array:get (XPath
        // 3.1 §3.11.1.2, §3.11.2.2): the argument converted by that
        // function's parameter (plan-0134 S2)
        Item::Map(m) => {
            let key = crate::funcs::prim(convert_fixed(f, 0, args.into_iter().next().unwrap_or_default(), cx)?);
            let [Item::Atomic(key)] = key.as_slice() else { unreachable!("converted to xs:anyAtomicType") };
            Ok(m.get(key).cloned().unwrap_or_default())
        }
        Item::Array(a) => {
            let k = crate::funcs::prim(convert_fixed(f, 0, args.into_iter().next().unwrap_or_default(), cx)?);
            let i = rt::array_index(&k, a.len(), "an array called as a function")?;
            Ok(a[i].clone())
        }
        Item::Function(fi) => call_fn(fi, args, cx),
        _ => unreachable!("arity_of answered"),
    }
}

/// Argument POSITION of a call of the function item F converted to its
/// parameter's type (plan-0134 S2), for a partial application's fixed
/// argument and a map's or an array's call: a named function by its
/// declared row (funcs::Builtin::convert_arg); a map by map:get's key
/// parameter, an array by array:get's position parameter (XPath 3.1
/// §3.11.1.2, §3.11.2.2); an inline function, a partial application or a
/// record's field item by its signature's parameter type (a closure the
/// context does not hold, as it is).
pub fn convert_fixed<'d>(f: &Item<'d>, position: usize, v: Seq<'d>, cx: &Cx<'_, 'd>) -> XdmResult<Seq<'d>> {
    use crate::plan::{ARRAY_NS, MAP_NS};
    let xp40 = cx.dynx().xp40.get();
    // map:get#2's and array:get#2's ids, by language, found once
    static GETS: std::sync::OnceLock<[Option<usize>; 4]> = std::sync::OnceLock::new();
    let gets = GETS.get_or_init(|| {
        let id = |ns, xp40| crate::funcs::function_id(ns, "get", 2, xp40);
        [id(MAP_NS, false), id(MAP_NS, true), id(ARRAY_NS, false), id(ARRAY_NS, true)]
    });
    let by = |id: Option<usize>, v: Seq<'d>| -> XdmResult<Seq<'d>> {
        match id.and_then(|id| crate::funcs::Builtin::from_id(id, 2)) {
            Some(b) => b.convert_arg(v, 1, cx.dynx()),
            None => Ok(v),
        }
    };
    match f {
        Item::Map(_) => by(gets[xp40 as usize], v),
        Item::Array(_) => by(gets[2 + xp40 as usize], v),
        Item::Function(fi) if fi.id < CLOSURE_BASE => match crate::funcs::Builtin::from_id(fi.id as usize, fi.arity) {
            Some(b) => b.convert_arg(v, position, cx.dynx()),
            None => Ok(v),
        },
        Item::Function(fi) => match signature(fi, Some(cx.dynx())).and_then(|s| s.params.get(position).cloned()) {
            Some(t) => coerce(v, &t, "a partial application's argument", cx.dynx()),
            None => Ok(v),
        },
        _ => Ok(v),
    }
}

fn call_fn<'d>(fi: &Rc<FnItem<'d>>, args: Vec<Seq<'d>>, cx: &Cx<'_, 'd>) -> XdmResult<Seq<'d>> {
    if fi.id < CLOSURE_BASE {
        let b = crate::funcs::Builtin::from_id(fi.id as usize, fi.arity)
            .ok_or_else(|| crate::plan::not_yet_error("missing function", format!("{}#{} as a function item", crate::funcs::table_name(fi.id as usize), fi.arity)))?;
        // a named function's body sees no focus of the caller (XPath 3.1
        // §3.1.5.1), only the one a focus-dependent reference captured
        let int = |k: usize| match fi.captured.get(k).map(Vec::as_slice) {
            Some([Item::Atomic(xdm::AtomicValue::Integer(n))]) => n.to_i64().unwrap_or(1) as usize,
            _ => 1,
        };
        let focus = match fi.captured.first().and_then(|s| s.first()) {
            Some(i) => Focus { item: Some(i.clone()), position: int(1), size: int(2) },
            None => Focus::absent(),
        };
        return b.call_values(args, &cx.with_focus(focus));
    }
    let closures = cx.dynx().closures.borrow();
    let c = closures.get((fi.id - CLOSURE_BASE) as usize).ok_or_else(|| XdmError::new("XPTY0004", "a function item from another evaluation"))?;
    match c {
        Closure::Inline(body) => {
            let body = Arc::clone(body);
            drop(closures);
            call_inline(&body, fi, args, cx)
        }
        Closure::Package { state, f } => {
            let (state, body) = (*state, Arc::clone(f));
            drop(closures);
            // the arguments are the caller's values; the body runs in the
            // package's context
            cx.dynx().in_package(state, || call_inline(&body, fi, args, cx))
        }
        // a record's field items: the arguments converted to the field's
        // declared types before the body (plan-0116 S2, cl plan-0112)
        Closure::RngNext(state) => {
            let next = splitmix(*state).0;
            drop(closures);
            record_field_arguments(RNG_RECORD, "next", args, cx.dynx())?;
            Ok(rng_map(next, cx.dynx()))
        }
        Closure::SchemaType(ty) => {
            let ty = *ty;
            drop(closures);
            Ok(ty.map(|t| schema_type_map(t, cx.dynx())).unwrap_or_default())
        }
        Closure::SchemaMatches(ty) => {
            let ty = *ty;
            drop(closures);
            let args = record_field_arguments(SCHEMA_TYPE_RECORD, "matches", args, cx.dynx())?;
            let t = SeqType { item: Some(crate::types::ItemT::Atomic(ty)), occ: crate::types::Occ::One };
            Ok(rt::boolean(ty == "anyAtomicType" || t.matches_in(&args[0], Some(cx.dynx()))))
        }
        Closure::SchemaConstructor(ty) => {
            let ty = *ty;
            drop(closures);
            let args = record_field_arguments(SCHEMA_TYPE_RECORD, "constructor", args, cx.dynx())?;
            // the constructor function's cast (spec:fn-40#constructor-functions-for-xsd-types
            // “Constructor functions for XML Schema built-in atomic types”)
            match args[0].as_slice() {
                [Item::Atomic(a)] => Ok(vec![Item::Atomic(xdm::rt::coerce::cast_atomic(a.clone(), ty)?)]),
                _ => Ok(Vec::new()),
            }
        }
        Closure::RngPermute(state) => {
            let mut s = *state;
            drop(closures);
            let args = record_field_arguments(RNG_RECORD, "permute", args, cx.dynx())?;
            // Fisher-Yates over the advanced state's stream, cl's
            // %RNG-PERMUTE: the same generator permutes the same sequence alike
            let mut v = args.into_iter().next().unwrap_or_default();
            for i in (1..v.len()).rev() {
                let (n, out) = splitmix(s);
                s = n;
                v.swap(i, (out % (i as u64 + 1)) as usize);
            }
            Ok(v)
        }
        Closure::RngTake(state) => {
            let mut s = *state;
            drop(closures);
            let args = record_field_arguments(RNG_RECORD, "take", args, cx.dynx())?;
            // COUNT numbers from this generator's state: its own number
            // first, then each next() generator's (F&O 4.0's take; cl's
            // %RNG-TAKE), the same SplitMix64 stream as rng_map's
            let count = match args[0].as_slice() {
                [Item::Atomic(xdm::AtomicValue::DerivedInteger(n, _) | xdm::AtomicValue::Integer(n))] => n.to_i64().filter(|n| *n <= crate::funcs::RANGE_LIMIT),
                _ => unreachable!("converted to xs:nonNegativeInteger"),
            };
            let count = count.ok_or_else(|| crate::plan::limit_error("XPDY0130", "a take beyond the materialization limit"))?;
            let mut out = Vec::with_capacity(count as usize);
            for _ in 0..count {
                let (n, o) = splitmix(s);
                s = n;
                out.extend(rt::double((o >> 11) as f64 / (1u64 << 53) as f64));
            }
            Ok(out)
        }
        Closure::Partial { pattern } => {
            let pattern = pattern.clone();
            drop(closures);
            let target = fi.captured[0].first().cloned().ok_or_else(|| XdmError::new("XPTY0004", "a partial application without a target"))?;
            let mut fixed = fi.captured[1..].iter().cloned();
            let mut supplied = args.into_iter();
            let full: Vec<Seq<'d>> = pattern.iter().map(|hole| if *hole { supplied.next().unwrap_or_default() } else { fixed.next().unwrap_or_default() }).collect();
            call_item(&target, full, cx)
        }
    }
}

/// An inline function's BODY called with ARGS: each converted to its
/// parameter's type, the body in an absent focus, the result converted —
/// one level of the evaluation's [`Recursion`] (cl plan-0627).
fn call_inline<'d>(body: &InlineFn, fi: &Rc<FnItem<'d>>, args: Vec<Seq<'d>>, cx: &Cx<'_, 'd>) -> XdmResult<Seq<'d>> {
    let _level = cx.dynx().descend(|| match &fi.name {
        Some(n) => format!("the function {}#{}", n.local, fi.arity),
        None => format!("an inline function of arity {}", fi.arity),
    })?;
    let mut vals = Vec::with_capacity(args.len());
    for (v, (_, t)) in args.into_iter().zip(&body.params) {
        vals.push(match t {
            Some(t) => coerce(v, t, "an inline function's argument", cx.dynx())?,
            None => v,
        });
    }
    let frame = Frame { locals: RefCell::new(vals), captured: &fi.captured, dynx: cx.dynx() };
    let inner = Cx::new(Focus::absent(), &frame);
    let out = body.body.eval(&inner)?;
    drop(_level);
    // a stylesheet function's body that ended in a call in tail position
    // (crate::xqeval::TailCall): that call run in this one's place (cl plan-0729 H1)
    let tail = cx.dynx().tail.borrow_mut().take();
    let out = match tail {
        Some((g, vals)) => crate::xqeval::tail_calls(g, vals, cx)?,
        None => out,
    };
    match &body.result {
        Some(t) => coerce(out, t, "an inline function's result", cx.dynx()),
        None => Ok(out),
    }
}

/// The function conversion rules (XPath 3.1 §3.1.5.2) toward a declared
/// sequence type: atomization, untypedAtomic cast, numeric and URI
/// promotion for an atomic item type; then the type itself, XPTY0004 when
/// the value does not match.
pub fn coerce<'d>(v: Seq<'d>, t: &SeqType, what: impl std::fmt::Display, d: &Dyn<'d>) -> XdmResult<Seq<'d>> {
    let v = match &t.item {
        Some(crate::types::ItemT::Atomic(name)) => {
            let atoms = crate::funcs::atomize(v)?;
            let mut out = Vec::with_capacity(atoms.len());
            for a in atoms {
                let Item::Atomic(a) = a else { unreachable!("atomized") };
                out.push(Item::Atomic(crate::funcs::convert_atomic_to(a, name, d.xp40.get())?));
            }
            out
        }
        // function coercion (XPath 3.1 §3.1.5.3): a function item given
        // for a function type is taken at its arity, its argument and
        // result types the coerced function's to check when it is called;
        // in 4.0 a substantively disjoint one is refused first
        // cl plan-0603: an item the function test's updating function
        // assertion does not admit is never coerced to it (XQUF 3.0 §2.3.2;
        // CL's FUNCTION-COERCION-APPLIES-P, decision 730 (a)); one it admits
        // is coerced to the test it marks
        Some(crate::types::ItemT::Asserted(m, inner)) => {
            if !v.iter().all(|i| m.admits(is_updating_in(i, Some(d)))) {
                return Err(XdmError::new("XPTY0004", format!("{what} is an updating function, or a simple one, its declared type does not admit (XQUF 3.0 §2.3.2)")));
            }
            return coerce(v, &SeqType { item: Some((**inner).clone()), occ: t.occ }, what, d);
        }
        Some(crate::types::ItemT::Function(g)) => {
            for i in &v {
                refuse_disjoint_function(i, g, d)?;
            }
            if t.occ.admits(v.len()) && v.iter().all(|i| arity_of(i) == Some(g.params.len())) {
                return Ok(v);
            }
            v
        }
        // a choice (spec:xpath-40#id-item-coercion-rules “Item Coercion Rules”, cl plan-0341): a value that matches is
        // taken as it is; else each alternative's coercion in order, the
        // first that succeeds
        Some(crate::types::ItemT::Choice(alts)) if !t.matches_in(&v, Some(d)) => {
            for alt in alts {
                let one = SeqType { item: Some(alt.clone()), occ: t.occ };
                if let Ok(c) = coerce(v.clone(), &one, what.to_string(), d) {
                    return Ok(c);
                }
            }
            v
        }
        // an enumeration type is xs:string restricted (spec:xpath-40#id-enumeration-types “Enumeration Types”; cl
        // plan-0341): atomized, an untypedAtomic cast to xs:string and an
        // xs:anyURI promoted to it, as the engine's coercion does
        Some(crate::types::ItemT::Enum(_)) => crate::funcs::atomize(v)?
            .into_iter()
            .map(|a| match a {
                Item::Atomic(xdm::AtomicValue::UntypedAtomic(u) | xdm::AtomicValue::AnyUri(u)) => Item::Atomic(xdm::AtomicValue::String(u, xdm::value::StrType::Str)),
                other => other,
            })
            .collect(),
        // a record's fields coerced each to its type, and a field it lacks
        // whose type admits () added as () (spec:xpath-40#id-coercion-rules “Coercion Rules”, the engine's:
        // record(x as xs:double) given {'x': 1} holds a double, and
        // record(a, c as xs:int?) given {'a': 0} has two keys)
        Some(crate::types::ItemT::Record(Some(fields))) => {
            let mut out = Vec::with_capacity(v.len());
            for i in v {
                out.push(match i {
                    Item::Map(m) => {
                        let mut c = (*m).clone();
                        for (key, value) in c.entries.iter_mut() {
                            if let Some((_, ft)) = fields.iter().find(|(f, _)| matches!(key, xdm::AtomicValue::String(s, _) | xdm::AtomicValue::UntypedAtomic(s) if **s == **f)) {
                                *value = coerce(std::mem::take(value), ft, what.to_string(), d)?;
                            }
                        }
                        for (f, ft) in fields {
                            let key = xdm::AtomicValue::String(f.as_str().into(), xdm::value::StrType::Str);
                            if c.get(&key).is_none() && ft.matches_in(&[], Some(d)) {
                                c.entries.push((key, Vec::new()));
                            }
                        }
                        xdm::rt::map_item(c)
                    }
                    other => other,
                });
            }
            out
        }
        _ => v,
    };
    if t.matches_in(&v, Some(d)) {
        Ok(v)
    } else {
        Err(XdmError::new("XPTY0004", format!("{what} does not match its declared type")))
    }
}

/// XPath 4.0's refusal at function coercion (spec:xpath-40#id-function-coercion “Function Coercion”: `A type error is
/// raised [err:XPTY0004] if, for any parameter type, or for the result
/// type, the relevant type in the signature of the supplied function and
/// the relevant type in the expected function type are substantively
/// disjoint'), cl plan-0089's REFUSE-SUBSTANTIVELY-DISJOINT-COERCION: in a
/// 4.0 evaluation only (3.1 makes no such refusal: plan-0099 S4), the
/// supplied item's own parameters — a lower-arity function's added ones
/// are the expected types themselves — and its result against the expected
/// type G's. A map is function(xs:anyAtomicType?) as item()* and an array
/// function(xs:integer) as item()* (cl plan-0089 Q3); an item whose
/// signature is not known, or of higher arity (another rule's error), is
/// not refused here.
pub fn refuse_disjoint_function<'d>(i: &Item<'d>, g: &crate::types::FnSig, d: &Dyn<'d>) -> XdmResult<()> {
    use crate::types::{substantively_disjoint, FnSig, ItemT, Occ, SeqType};
    if !d.xp40.get() {
        return Ok(());
    }
    let container = |p: &'static str| FnSig { params: vec![SeqType { item: Some(ItemT::Atomic(p)), occ: if p == "integer" { Occ::One } else { Occ::Opt } }], result: SeqType::any() };
    let sig = match i {
        Item::Function(f) => signature(f, Some(d)),
        Item::Map(_) => Some(container("anyAtomicType")),
        Item::Array(_) => Some(container("integer")),
        _ => None,
    };
    let Some(sig) = sig else { return Ok(()) };
    if sig.params.len() > g.params.len() {
        return Ok(());
    }
    for (k, (p, q)) in sig.params.iter().zip(&g.params).enumerate() {
        if substantively_disjoint(p, q) {
            return Err(XdmError::new("XPTY0004", format!("function coercion: the supplied function's parameter {} and the expected type's are substantively disjoint", k + 1)));
        }
    }
    if substantively_disjoint(&sig.result, &g.result) {
        return Err(XdmError::new("XPTY0004", "function coercion: the supplied function's result type and the expected one are substantively disjoint"));
    }
    Ok(())
}

/// The memory a folded constant may hold while it is evaluated (cl
/// plan-0458): past it the fold is abandoned, and the subtree evaluated
/// later under the host's quota.
pub const FOLD_BYTES: u64 = 16 << 20;

/// Evaluate E in a context of its own (no focus, no variables) in at most
/// STEPS steps: a folded constant (cl plan-0445: a fold is held to a budget
/// of its own, since no host's quota is armed at compile time), and, where
/// the program's allocator counts, in at most [`FOLD_BYTES`] (cl
/// plan-0458: a builtin folded asks as one evaluated does).
pub fn eval_bare<'d>(e: &Expr, focus: Focus<'d>, xp40: bool, steps: u64) -> XdmResult<Seq<'d>> {
    eval_bare_under(e, focus, xp40, steps, None)
}

/// [`eval_bare`] with COLLATION the default collation (cl plan-0666: a
/// folded comparison's).
pub fn eval_bare_under<'d>(e: &Expr, focus: Focus<'d>, xp40: bool, steps: u64, collation: Option<&str>) -> XdmResult<Seq<'d>> {
    let d = Dyn::empty();
    d.xp40.set(xp40);
    *d.default_collation.borrow_mut() = collation.map(str::to_string);
    let memory = xdm::metered::installed().then_some(FOLD_BYTES);
    d.meter.arm(Quota { steps: Some(steps), memory, ..Quota::default() }).expect("a fold's ceiling is set only where the allocator counts");
    let frame = Frame::new(&d);
    e.eval(&Cx::new(focus, &frame))
}
