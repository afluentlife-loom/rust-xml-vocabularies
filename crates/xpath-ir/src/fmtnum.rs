//! fn:format-number (F&O 3.1 §4.7), with the picture analysed at run time
//! — an XPath picture is a value, not a literal the Lisp compiler saw. The
//! rules are the CL engine's (src/fn/format-number.lisp: %PARSE-SUB-PICTURE,
//! VALIDATE-SUB-PICTURE, FORMAT-POSITIVE-WITH-SUB-PICTURE), each FODF1310
//! the case that asks for it there; the arithmetic is exact over a decimal
//! digit string and a power of ten, a double read from its shortest
//! round-trip rendering as the engine's %EXACT-RATIONAL reads it.

use xdm::rt::{self, Item, Seq};
use xdm::{AtomicValue, XdmError, XdmResult};

/// A decimal format's properties (F&O 3.1 §4.7.1; XPath 3.1 §2.1.1).
#[derive(Clone, Debug, PartialEq)]
pub struct DecimalFormat {
    pub decimal_separator: char,
    pub grouping_separator: char,
    pub digit: char,
    pub zero_digit: char,
    pub pattern_separator: char,
    pub minus_sign: char,
    pub percent: char,
    pub per_mille: char,
    pub exponent: char,
    pub nan: String,
    pub infinity: String,
}

impl Default for DecimalFormat {
    fn default() -> Self {
        DecimalFormat {
            decimal_separator: '.',
            grouping_separator: ',',
            digit: '#',
            zero_digit: '0',
            pattern_separator: ';',
            minus_sign: '-',
            percent: '%',
            per_mille: '\u{2030}',
            exponent: 'e',
            nan: "NaN".into(),
            infinity: "Infinity".into(),
        }
    }
}

impl DecimalFormat {
    /// The format with PROPERTIES set, as a QT3 environment's
    /// `<decimal-format>` gives them (SET-DECIMAL-FORMAT-PROPERTY): infinity
    /// and NaN whole, every other property its first character.
    pub fn with(properties: &[(String, String)]) -> DecimalFormat {
        let mut df = DecimalFormat::default();
        for (k, v) in properties {
            let Some(c) = v.chars().next() else { continue };
            match k.as_str() {
                "decimal-separator" => df.decimal_separator = c,
                "grouping-separator" => df.grouping_separator = c,
                "infinity" => df.infinity = v.clone(),
                "minus-sign" => df.minus_sign = c,
                "NaN" => df.nan = v.clone(),
                "percent" => df.percent = c,
                "per-mille" => df.per_mille = c,
                "zero-digit" => df.zero_digit = c,
                "digit" => df.digit = c,
                "pattern-separator" => df.pattern_separator = c,
                "exponent-separator" => df.exponent = c,
                _ => {}
            }
        }
        df
    }

    fn digit_value(&self, c: char) -> Option<u32> {
        let v = (c as u32).wrapping_sub(self.zero_digit as u32);
        (v <= 9).then_some(v)
    }

    fn active(&self, c: char) -> bool {
        self.digit_value(c).is_some() || c == self.digit || c == self.decimal_separator || c == self.grouping_separator
    }
}

fn bad(msg: impl Into<String>) -> XdmError {
    XdmError::new("FODF1310", msg.into())
}

/// One analysed sub-picture (F&O 3.1 §4.7.4).
#[derive(Clone, Debug, Default)]
struct SubPic {
    prefix: String,
    suffix: String,
    min_int: usize,
    min_frac: usize,
    max_frac: usize,
    int_groups: Vec<usize>,
    regular: Option<usize>,
    frac_groups: Vec<usize>,
    multiplier: u32,
    exp_char: Option<char>,
    min_exp: usize,
    scale: usize,
}

/// The exponent-separator-sign's index: the format's exponent character
/// preceded and followed (anywhere) by an active character; more than one
/// is FODF1310.
fn exponent_position(p: &[char], df: &DecimalFormat) -> XdmResult<Option<usize>> {
    let signs: Vec<usize> = (0..p.len()).filter(|&i| p[i] == df.exponent && p[..i].iter().any(|c| df.active(*c)) && p[i + 1..].iter().any(|c| df.active(*c))).collect();
    if signs.len() > 1 {
        return Err(bad("more than one exponent separator"));
    }
    Ok(signs.first().copied())
}

fn validate(p: &[char], df: &DecimalFormat, first: usize, last: usize) -> XdmResult<()> {
    let exp = exponent_position(p, df)?;
    let mantissa = &p[..exp.unwrap_or(p.len())];
    if !mantissa.iter().any(|c| df.digit_value(*c).is_some() || *c == df.digit) {
        return Err(bad("the mantissa has no digit or digit-sign"));
    }
    if p.windows(2).any(|w| w[0] == df.grouping_separator && w[1] == df.grouping_separator) {
        return Err(bad("two adjacent grouping separators"));
    }
    if let Some(e) = exp {
        if p.contains(&df.percent) || p.contains(&df.per_mille) {
            return Err(bad("a percent or per-mille sign with an exponent"));
        }
        let after = &p[e + 1..];
        if !(after.iter().any(|c| df.digit_value(*c).is_some()) && after.iter().all(|c| df.digit_value(*c).is_some() || !df.active(*c))) {
            return Err(bad("the exponent separator must be followed by digits only"));
        }
    }
    if p.iter().filter(|c| **c == df.decimal_separator).count() > 1 {
        return Err(bad("more than one decimal separator"));
    }
    if p.iter().filter(|c| **c == df.percent || **c == df.per_mille).count() > 1 {
        return Err(bad("more than one percent or per-mille sign"));
    }
    let body_end = exp.unwrap_or(last + 1);
    if p[first..body_end].iter().any(|c| !df.active(*c)) {
        return Err(bad("a passive character between the digits of a picture"));
    }
    let body = &p[first..body_end];
    let (int_part, frac_part) = match body.iter().position(|c| *c == df.decimal_separator) {
        Some(d) => (&body[..d], &body[d + 1..]),
        None => (body, &[][..]),
    };
    if int_part.last() == Some(&df.grouping_separator) {
        return Err(bad("a grouping separator at the end of the integer part"));
    }
    if frac_part.first() == Some(&df.grouping_separator) {
        return Err(bad("a grouping separator immediately after the decimal separator"));
    }
    let mut mandatory = false;
    for c in int_part {
        if df.digit_value(*c).is_some() {
            mandatory = true;
        } else if *c == df.digit && mandatory {
            return Err(bad("an optional digit after a mandatory one in the integer part"));
        }
    }
    let mut optional = false;
    for c in frac_part {
        if *c == df.digit {
            optional = true;
        } else if df.digit_value(*c).is_some() && optional {
            return Err(bad("a mandatory digit after an optional one in the fractional part"));
        }
    }
    Ok(())
}

fn analyse(picture: &str, df: &DecimalFormat) -> XdmResult<SubPic> {
    let p: Vec<char> = picture.chars().collect();
    let first = p.iter().position(|c| df.active(*c)).ok_or_else(|| bad("the picture has no digit or digit-sign"))?;
    let last = p.iter().rposition(|c| df.active(*c)).expect("one active");
    validate(&p, df, first, last)?;
    let exp = exponent_position(&p, df)?;
    let mut sp = SubPic { prefix: p[..first].iter().collect(), multiplier: 1, ..Default::default() };
    let mut suffix: String = p[last + 1..].iter().collect();
    let body_end = exp.unwrap_or(last + 1);
    if let Some(e) = exp {
        let mut k = e + 1;
        while k < p.len() && df.digit_value(p[k]).is_some() {
            k += 1;
        }
        sp.exp_char = Some(p[e]);
        sp.min_exp = k - e - 1;
        suffix = p[k..].iter().collect();
    }
    sp.suffix = suffix;
    if p.contains(&df.percent) {
        sp.multiplier = 100;
    } else if p.contains(&df.per_mille) {
        sp.multiplier = 1000;
    }
    let body = &p[first..body_end];
    let (int_part, frac_part) = match body.iter().position(|c| *c == df.decimal_separator) {
        Some(d) => (&body[..d], &body[d + 1..]),
        None => (body, &[][..]),
    };
    // the integer part, right to left: grouping positions, mandatory digits
    let (mut pos, mut groups, mut mandatory, mut int_optional) = (0usize, Vec::new(), 0usize, false);
    for c in int_part.iter().rev() {
        if *c == df.grouping_separator {
            if pos > 0 && !groups.contains(&pos) {
                groups.push(pos);
            }
        } else if *c == df.digit {
            pos += 1;
            int_optional = true;
        } else if df.digit_value(*c).is_some() {
            pos += 1;
            mandatory += 1;
        }
    }
    groups.sort_unstable();
    sp.min_int = mandatory;
    sp.scale = mandatory;
    if let Some(&g) = groups.first() {
        if groups.iter().all(|p| p % g == 0) && (g..pos).step_by(g).all(|m| groups.contains(&m)) {
            sp.regular = Some(g);
        }
    }
    sp.int_groups = groups;
    // the fractional part
    let (mut minf, mut maxf, mut fg) = (0, 0, Vec::new());
    for c in frac_part {
        if *c == df.grouping_separator {
            if maxf > 0 {
                fg.push(maxf);
            }
        } else if *c == df.digit {
            maxf += 1;
        } else if df.digit_value(*c).is_some() {
            maxf += 1;
            minf += 1;
        }
    }
    sp.min_frac = minf;
    sp.max_frac = maxf;
    sp.frac_groups = fg;
    // §4.7.4's three adjustments
    if sp.min_int == 0 && sp.max_frac == 0 {
        if sp.exp_char.is_some() {
            sp.min_frac = 1;
            sp.max_frac = 1;
        } else {
            sp.min_int = 1;
        }
    }
    if sp.exp_char.is_some() && sp.min_int == 0 && int_optional {
        sp.min_int = 1;
    }
    if sp.min_int == 0 && sp.min_frac == 0 {
        sp.min_frac = 1;
    }
    Ok(sp)
}

/// DIGITS × 10^EXP rounded half to even to an integer, as a digit string.
fn round_half_even(digits: &str, exp: i64) -> String {
    if exp >= 0 {
        return format!("{digits}{}", "0".repeat(exp as usize));
    }
    let cut = (-exp) as usize;
    let padded = format!("{}{digits}", "0".repeat((cut + 1).saturating_sub(digits.len())));
    let (kept, dropped) = padded.split_at(padded.len() - cut);
    let first = dropped.as_bytes()[0];
    let rest_nonzero = dropped.bytes().skip(1).any(|b| b != b'0');
    let last_odd = (kept.as_bytes()[kept.len() - 1] - b'0') % 2 == 1;
    if !(first > b'5' || (first == b'5' && (rest_nonzero || last_odd))) {
        return kept.to_string();
    }
    let mut out: Vec<u8> = kept.bytes().collect();
    let mut i = out.len();
    loop {
        if i == 0 {
            out.insert(0, b'1');
            break;
        }
        i -= 1;
        if out[i] == b'9' {
            out[i] = b'0';
        } else {
            out[i] += 1;
            break;
        }
    }
    String::from_utf8(out).expect("ASCII digits")
}

fn family(digits: &str, zero: char) -> String {
    digits.chars().map(|c| char::from_u32(zero as u32 + (c as u32 - '0' as u32)).unwrap_or(c)).collect()
}

/// A finite non-negative number's shortest decimal rendering as DIGITS ×
/// 10^EXP (no leading zeros; "0" for zero).
fn sci_digits(sci: &str) -> (String, i64) {
    let (mant, e) = sci.split_once('e').expect("{:e} has an exponent");
    let e: i64 = e.parse().expect("an integer exponent");
    let frac_len = mant.split_once('.').map(|(_, f)| f.len() as i64).unwrap_or(0);
    let digits: String = mant.chars().filter(|c| c.is_ascii_digit()).collect();
    let digits = digits.trim_start_matches('0');
    (if digits.is_empty() { "0".to_string() } else { digits.to_string() }, e - frac_len)
}

/// The non-negative value DIGITS × 10^EXP formatted by SP.
fn format_positive(digits: &str, mut exp: i64, sp: &SubPic, df: &DecimalFormat) -> String {
    let zero = digits.bytes().all(|b| b == b'0');
    let mut exp_out: i64 = 0;
    if sp.exp_char.is_some() && !zero {
        // the mantissa in [10^(N-1), 10^N), N the scaling factor
        exp_out = digits.len() as i64 + exp - sp.scale as i64;
        exp -= exp_out;
    }
    let scale = sp.max_frac;
    let scaled = round_half_even(digits, exp + scale as i64);
    let scaled = format!("{}{scaled}", "0".repeat((scale + 1).saturating_sub(scaled.len())));
    let (int_part, frac_part) = scaled.split_at(scaled.len() - scale);
    let int_part = int_part.trim_start_matches('0');
    let int_digits = if int_part.is_empty() && sp.min_int == 0 {
        String::new()
    } else {
        let int_part = if int_part.is_empty() { "0" } else { int_part };
        format!("{}{int_part}", "0".repeat(sp.min_int.saturating_sub(int_part.len())))
    };
    let mut frac = frac_part.to_string();
    while frac.len() > sp.min_frac && frac.ends_with('0') {
        frac.pop();
    }
    let mut out = sp.prefix.clone();
    let int_chars: Vec<char> = family(&int_digits, df.zero_digit).chars().collect();
    let mut grouped = Vec::new();
    for (slot, c) in int_chars.iter().rev().enumerate() {
        let group = match sp.regular {
            Some(g) => slot % g == 0,
            None => sp.int_groups.contains(&slot),
        };
        if slot > 0 && group {
            grouped.push(df.grouping_separator);
        }
        grouped.push(*c);
    }
    out.extend(grouped.iter().rev());
    if !frac.is_empty() {
        out.push(df.decimal_separator);
        for (i, c) in family(&frac, df.zero_digit).chars().enumerate() {
            if sp.frac_groups.contains(&i) {
                out.push(df.grouping_separator);
            }
            out.push(c);
        }
    }
    if let Some(e) = sp.exp_char {
        out.push(e);
        if exp_out < 0 {
            out.push(df.minus_sign);
        }
        let es = exp_out.unsigned_abs().to_string();
        out.push_str(&family(&format!("{}{es}", "0".repeat(sp.min_exp.saturating_sub(es.len()))), df.zero_digit));
    }
    out.push_str(&sp.suffix);
    out
}

/// fn:format-number(VALUE, PICTURE) under the decimal format DF.
pub fn format_number<'d>(value: &[Item<'_>], picture: &str, df: &DecimalFormat) -> XdmResult<Seq<'d>> {
    let v = match value {
        [] => None,
        [one] => Some(match one.atomize()?.primitive() {
            AtomicValue::UntypedAtomic(s) => AtomicValue::Double(rt::number(&AtomicValue::UntypedAtomic(s))),
            a @ (AtomicValue::Integer(_) | AtomicValue::Decimal(_) | AtomicValue::Double(_) | AtomicValue::Float(_)) => a,
            a => return Err(XdmError::new("XPTY0004", format!("fn:format-number: an {} is not numeric", a.type_name()))),
        }),
        _ => return Err(XdmError::new("XPTY0004", "fn:format-number: more than one item")),
    };
    let pc: Vec<char> = picture.chars().collect();
    let seps: Vec<usize> = (0..pc.len()).filter(|&i| pc[i] == df.pattern_separator).collect();
    if seps.len() > 1 {
        return Err(bad("more than one pattern separator"));
    }
    let (pos, neg): (String, Option<String>) = match seps.first() {
        Some(&i) => (pc[..i].iter().collect(), Some(pc[i + 1..].iter().collect())),
        None => (picture.to_string(), None),
    };
    let negative = match &v {
        Some(AtomicValue::Integer(i)) => i.is_negative(),
        Some(AtomicValue::Decimal(d)) => d.is_negative(),
        Some(AtomicValue::Double(d)) => !d.is_nan() && (*d < 0.0 || (*d == 0.0 && d.is_sign_negative())),
        Some(AtomicValue::Float(d)) => !d.is_nan() && (*d < 0.0 || (*d == 0.0 && d.is_sign_negative())),
        _ => false,
    };
    // the sub-picture the sign chooses is the one analysed (and refused)
    let sp = match (&neg, negative) {
        (Some(n), true) => analyse(n, df)?,
        _ => analyse(&pos, df)?,
    };
    let implicit = negative && neg.is_none();
    let sign = if implicit { df.minus_sign.to_string() } else { String::new() };
    let nan = || Ok(rt::string(&df.nan));
    let inf = |sp: &SubPic| Ok(rt::string(&format!("{sign}{}{}{}", sp.prefix, df.infinity, sp.suffix)));
    let shift = match sp.multiplier {
        100 => 2,
        1000 => 3,
        _ => 0,
    };
    let (digits, exp) = match v {
        None => return nan(),
        Some(AtomicValue::Double(d)) => {
            if d.is_nan() {
                return nan();
            }
            // the adjusted number in the double's own arithmetic: overflow
            // is infinity
            let a = d.abs() * sp.multiplier as f64;
            if a.is_infinite() {
                return inf(&sp);
            }
            sci_digits(&format!("{a:e}"))
        }
        Some(AtomicValue::Float(d)) => {
            if d.is_nan() {
                return nan();
            }
            let a = d.abs() * sp.multiplier as f32;
            if a.is_infinite() {
                return inf(&sp);
            }
            sci_digits(&format!("{a:e}"))
        }
        Some(AtomicValue::Integer(i)) => (i.abs().to_string(), shift),
        Some(AtomicValue::Decimal(d)) => (d.unscaled.abs().to_string(), shift - d.scale as i64),
        Some(_) => unreachable!("numerics only"),
    };
    Ok(rt::string(&format!("{sign}{}", format_positive(&digits, exp, &sp, df))))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn f(v: f64, p: &str) -> String {
        format_number(&rt::double(v), p, &DecimalFormat::default()).map(|s| s[0].string_value().unwrap()).unwrap_or_else(|e| e.code)
    }

    #[test]
    fn the_sections_examples() {
        assert_eq!(f(12345.6, "#,###.00"), "12,345.60");
        assert_eq!(f(12345678.9, "9,999.99"), "12,345,678.90");
        assert_eq!(f(12345678.9, "0,000.00"), "12,345,678.90");
        assert_eq!(f(0.4857, "###.###%"), "48.57%");
        assert_eq!(f(-6.0, "#;(#)"), "(6)");
        assert_eq!(f(1234.5678, "00.000e0"), "12.346e2");
        assert_eq!(f(0.234, "#.00e0"), "0.23e0");
        assert_eq!(f(0.234, ".00e0"), ".23e0");
        assert_eq!(f(1e25, "#"), "10000000000000000000000000");
        assert_eq!(f(-0.0, "0"), "-0");
        assert_eq!(f(12345.6789, "#.#,##,#"), "12345.6,78,9");
        // one separator at 2 and four digit signs beyond: not regular
        assert_eq!(f(642120.0, "####,##"), "6421,20");
    }
}
