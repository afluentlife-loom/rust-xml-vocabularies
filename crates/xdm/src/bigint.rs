//! xs:integer's value space, unbounded (XSD 1.1 Part 2 §3.4.13: "the
//! standard mathematical concept of the integer numbers"), written here
//! rather than taken from a crate (plan-0025 S1).
//!
//! [`Int`] is ONE representation with two storages: an `i64` when the
//! value fits, a sign and magnitude ([`BigInt`]) when it does not —
//! normalised, so a value that fits an `i64` is never `Big`, and derived
//! equality and hashing are the value's. Swift's kernel (plan-0019,
//! Sources/XDM/BigInt.swift) chose the same shape over a second
//! `AtomicValue` variant, after the second variant had cost it four
//! bugs in map keys, annotations and default arms. Small values keep the
//! i64 path (a checked operation, no allocation); only a result past it
//! allocates.

use std::cmp::Ordering;
use std::fmt;
use std::rc::Rc;

/// A signed integer of any size: little-endian base-2^32 limbs,
/// normalised (no high zero limb; zero is the empty magnitude, never
/// negative).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct BigInt {
    neg: bool,
    mag: Vec<u32>,
}

fn trim(v: &mut Vec<u32>) {
    while v.last() == Some(&0) {
        v.pop();
    }
}

fn cmp_mag(a: &[u32], b: &[u32]) -> Ordering {
    a.len().cmp(&b.len()).then_with(|| a.iter().rev().cmp(b.iter().rev()))
}

fn add_mag(a: &[u32], b: &[u32]) -> Vec<u32> {
    let (a, b) = if a.len() >= b.len() { (a, b) } else { (b, a) };
    let mut out = Vec::with_capacity(a.len() + 1);
    let mut carry = 0u64;
    for i in 0..a.len() {
        let s = a[i] as u64 + *b.get(i).unwrap_or(&0) as u64 + carry;
        out.push(s as u32);
        carry = s >> 32;
    }
    if carry != 0 {
        out.push(carry as u32);
    }
    out
}

/// A - B, |A| >= |B|.
fn sub_mag(a: &[u32], b: &[u32]) -> Vec<u32> {
    let mut out = Vec::with_capacity(a.len());
    let mut borrow = 0i64;
    for i in 0..a.len() {
        let mut d = a[i] as i64 - *b.get(i).unwrap_or(&0) as i64 - borrow;
        borrow = if d < 0 {
            d += 1 << 32;
            1
        } else {
            0
        };
        out.push(d as u32);
    }
    trim(&mut out);
    out
}

fn mul_mag(a: &[u32], b: &[u32]) -> Vec<u32> {
    if a.is_empty() || b.is_empty() {
        return Vec::new();
    }
    let mut out = vec![0u32; a.len() + b.len()];
    for (i, &x) in a.iter().enumerate() {
        let mut carry = 0u64;
        for (j, &y) in b.iter().enumerate() {
            let t = x as u64 * y as u64 + out[i + j] as u64 + carry;
            out[i + j] = t as u32;
            carry = t >> 32;
        }
        out[i + b.len()] = carry as u32;
    }
    trim(&mut out);
    out
}

/// (A / D, A % D) for a one-limb divisor D > 0.
fn divrem_small(a: &[u32], d: u32) -> (Vec<u32>, u32) {
    let mut q = vec![0u32; a.len()];
    let mut r = 0u64;
    for i in (0..a.len()).rev() {
        let cur = (r << 32) | a[i] as u64;
        q[i] = (cur / d as u64) as u32;
        r = cur % d as u64;
    }
    trim(&mut q);
    (q, r as u32)
}

/// (A / B, A % B) for B non-zero: Knuth's algorithm D (TAOCP vol. 2
/// §4.3.1), base 2^32.
fn divrem_mag(a: &[u32], b: &[u32]) -> (Vec<u32>, Vec<u32>) {
    if cmp_mag(a, b) == Ordering::Less {
        return (Vec::new(), a.to_vec());
    }
    if b.len() == 1 {
        let (q, r) = divrem_small(a, b[0]);
        return (q, if r == 0 { Vec::new() } else { vec![r] });
    }
    // D1: normalise so the divisor's top limb has its high bit set
    let s = b[b.len() - 1].leading_zeros();
    let shl = |v: &[u32], extra: bool| -> Vec<u32> {
        let mut out = Vec::with_capacity(v.len() + 1);
        let mut carry = 0u32;
        for &x in v {
            out.push(if s == 0 { x } else { (x << s) | carry });
            carry = if s == 0 { 0 } else { x >> (32 - s) };
        }
        if extra {
            out.push(carry);
        }
        out
    };
    let v = shl(b, false);
    let mut u = shl(a, true);
    let (n, m) = (v.len(), a.len() - b.len());
    let mut q = vec![0u32; m + 1];
    let base = 1u64 << 32;
    for j in (0..=m).rev() {
        // D3: estimate the quotient digit
        let num = ((u[j + n] as u64) << 32) | u[j + n - 1] as u64;
        let mut qhat = num / v[n - 1] as u64;
        let mut rhat = num % v[n - 1] as u64;
        while qhat >= base || qhat * v[n - 2] as u64 > ((rhat << 32) | u[j + n - 2] as u64) {
            qhat -= 1;
            rhat += v[n - 1] as u64;
            if rhat >= base {
                break;
            }
        }
        // D4: multiply and subtract
        let mut borrow = 0i64;
        let mut carry = 0u64;
        for i in 0..n {
            let p = qhat * v[i] as u64 + carry;
            carry = p >> 32;
            let t = u[i + j] as i64 - borrow - (p & 0xffff_ffff) as i64;
            u[i + j] = t as u32;
            borrow = if t < 0 { 1 } else { 0 };
        }
        let t = u[j + n] as i64 - borrow - carry as i64;
        u[j + n] = t as u32;
        // D5/D6: the estimate was one too large; add back
        if t < 0 {
            qhat -= 1;
            let mut c = 0u64;
            for i in 0..n {
                let s2 = u[i + j] as u64 + v[i] as u64 + c;
                u[i + j] = s2 as u32;
                c = s2 >> 32;
            }
            u[j + n] = u[j + n].wrapping_add(c as u32);
        }
        q[j] = qhat as u32;
    }
    trim(&mut q);
    // D8: unnormalise the remainder
    u.truncate(n);
    let mut r = vec![0u32; n];
    for i in 0..n {
        r[i] = if s == 0 { u[i] } else { (u[i] >> s) | u.get(i + 1).map_or(0, |&h| h << (32 - s)) };
    }
    trim(&mut r);
    (q, r)
}

impl BigInt {
    pub fn zero() -> Self {
        BigInt { neg: false, mag: Vec::new() }
    }

    fn from_parts(neg: bool, mut mag: Vec<u32>) -> Self {
        trim(&mut mag);
        let neg = neg && !mag.is_empty();
        BigInt { neg, mag }
    }

    pub fn from_u128(v: u128) -> Self {
        let mag = (0..4).map(|i| (v >> (32 * i)) as u32).collect();
        BigInt::from_parts(false, mag)
    }

    pub fn from_i128(v: i128) -> Self {
        let mut b = BigInt::from_u128(v.unsigned_abs());
        b.neg = v < 0;
        b
    }

    pub fn is_zero(&self) -> bool {
        self.mag.is_empty()
    }

    pub fn is_negative(&self) -> bool {
        self.neg
    }

    /// The value as an i128, when it fits.
    pub fn to_i128(&self) -> Option<i128> {
        if self.mag.len() > 4 {
            return None;
        }
        let m = self.mag.iter().enumerate().fold(0u128, |acc, (i, &l)| acc | (l as u128) << (32 * i));
        if self.neg {
            if m <= i128::MAX as u128 + 1 { Some((m as i128).wrapping_neg()) } else { None }
        } else {
            i128::try_from(m).ok()
        }
    }

    /// Digits, an optional sign first; None for anything else.
    pub fn parse(s: &str) -> Option<Self> {
        let (neg, digits) = match s.as_bytes().first() {
            Some(b'-') => (true, &s[1..]),
            Some(b'+') => (false, &s[1..]),
            _ => (false, s),
        };
        if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let mut mag: Vec<u32> = Vec::new();
        let first = digits.len() % 9;
        let mut chunks = Vec::new();
        if first > 0 {
            chunks.push(&digits[..first]);
        }
        let mut i = first;
        while i < digits.len() {
            chunks.push(&digits[i..i + 9]);
            i += 9;
        }
        for c in chunks {
            let k: u32 = c.parse().ok()?;
            let scale = 10u32.pow(c.len() as u32);
            // mag = mag * scale + k
            let mut carry = k as u64;
            for l in mag.iter_mut() {
                let t = *l as u64 * scale as u64 + carry;
                *l = t as u32;
                carry = t >> 32;
            }
            if carry != 0 {
                mag.push(carry as u32);
            }
        }
        Some(BigInt::from_parts(neg, mag))
    }

    pub fn neg(&self) -> Self {
        BigInt::from_parts(!self.neg, self.mag.clone())
    }

    pub fn abs(&self) -> Self {
        BigInt::from_parts(false, self.mag.clone())
    }

    pub fn add(&self, o: &BigInt) -> Self {
        if self.neg == o.neg {
            return BigInt::from_parts(self.neg, add_mag(&self.mag, &o.mag));
        }
        match cmp_mag(&self.mag, &o.mag) {
            Ordering::Equal => BigInt::zero(),
            Ordering::Greater => BigInt::from_parts(self.neg, sub_mag(&self.mag, &o.mag)),
            Ordering::Less => BigInt::from_parts(o.neg, sub_mag(&o.mag, &self.mag)),
        }
    }

    pub fn sub(&self, o: &BigInt) -> Self {
        self.add(&o.neg())
    }

    pub fn mul(&self, o: &BigInt) -> Self {
        BigInt::from_parts(self.neg != o.neg, mul_mag(&self.mag, &o.mag))
    }

    /// (quotient truncated toward zero, remainder with the dividend's
    /// sign) — F&O 3.1 §4.2.5 idiv and §4.2.6 mod; None for a zero
    /// divisor.
    pub fn div_rem(&self, o: &BigInt) -> Option<(BigInt, BigInt)> {
        if o.is_zero() {
            return None;
        }
        let (q, r) = divrem_mag(&self.mag, &o.mag);
        Some((BigInt::from_parts(self.neg != o.neg, q), BigInt::from_parts(self.neg, r)))
    }

    /// 2^K times self.
    pub fn shl(&self, k: u32) -> Self {
        let (limbs, bits) = ((k / 32) as usize, k % 32);
        let mut mag = vec![0u32; limbs];
        let mut carry = 0u32;
        for &x in &self.mag {
            mag.push(if bits == 0 { x } else { (x << bits) | carry });
            carry = if bits == 0 { 0 } else { x >> (32 - bits) };
        }
        mag.push(carry);
        BigInt::from_parts(self.neg, mag)
    }

    /// The number of significant bits of the magnitude.
    pub fn bits(&self) -> u64 {
        match self.mag.last() {
            None => 0,
            Some(&top) => 32 * (self.mag.len() as u64 - 1) + (32 - top.leading_zeros()) as u64,
        }
    }

    /// The decimal digits of the magnitude.
    fn mag_digits(&self) -> String {
        if self.mag.is_empty() {
            return "0".into();
        }
        let mut parts = Vec::new();
        let mut m = self.mag.clone();
        while !m.is_empty() {
            let (q, r) = divrem_small(&m, 1_000_000_000);
            parts.push(r);
            m = q;
        }
        let mut s = parts.last().unwrap().to_string();
        for p in parts.iter().rev().skip(1) {
            s.push_str(&format!("{p:09}"));
        }
        s
    }

    /// The nearest double (ties to even): Rust's float parse of the
    /// digits is correctly rounded.
    pub fn to_f64(&self) -> f64 {
        self.to_string().parse().unwrap_or(f64::NAN)
    }

    /// The exact integer a finite double's value is, truncated toward
    /// zero first (F&O 3.1 §19.1.2.3 casting to xs:integer); None for NaN
    /// and the infinities. Past 2^53 every double is an integer, and its
    /// binary value is the answer — never a shorter decimal that rounds
    /// to the same double (David, 2026-10-28; QT4 xs-double-006/-007).
    pub fn from_f64_trunc(x: f64) -> Option<Self> {
        if !x.is_finite() {
            return None;
        }
        let t = x.trunc();
        let bits = t.to_bits();
        let neg = bits >> 63 == 1;
        let exp = ((bits >> 52) & 0x7ff) as i32;
        if exp == 0 {
            return Some(BigInt::zero()); // zero or a subnormal, truncated
        }
        let mantissa = (bits & ((1u64 << 52) - 1)) | (1u64 << 52);
        let e = exp - 1075; // value = mantissa * 2^e
        let m = BigInt::from_u128(mantissa as u128);
        let v = if e >= 0 { m.shl(e as u32) } else { BigInt::from_u128((mantissa >> (-e).min(63)) as u128) };
        Some(if neg { v.neg() } else { v })
    }
}

impl Ord for BigInt {
    fn cmp(&self, o: &Self) -> Ordering {
        match (self.neg, o.neg) {
            (false, true) => Ordering::Greater,
            (true, false) => Ordering::Less,
            (false, false) => cmp_mag(&self.mag, &o.mag),
            (true, true) => cmp_mag(&o.mag, &self.mag),
        }
    }
}

impl PartialOrd for BigInt {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}

impl fmt::Display for BigInt {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.neg {
            f.write_str("-")?;
        }
        f.write_str(&self.mag_digits())
    }
}

/// An xs:integer: an `i64` when it fits, a [`BigInt`] when it does not
/// (never a `Big` that fits — equality and hashing rely on it).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Int {
    Small(i64),
    Big(Rc<BigInt>),
}

impl From<i64> for Int {
    fn from(i: i64) -> Self {
        Int::Small(i)
    }
}

impl From<BigInt> for Int {
    fn from(b: BigInt) -> Self {
        match b.to_i128().and_then(|v| i64::try_from(v).ok()) {
            Some(i) => Int::Small(i),
            None => Int::Big(Rc::new(b)),
        }
    }
}

impl Int {
    pub fn from_i128(v: i128) -> Self {
        match i64::try_from(v) {
            Ok(i) => Int::Small(i),
            Err(_) => Int::Big(Rc::new(BigInt::from_i128(v))),
        }
    }

    pub fn from_u64(v: u64) -> Self {
        Int::from_i128(v as i128)
    }

    fn big(&self) -> BigInt {
        match self {
            Int::Small(i) => BigInt::from_i128(*i as i128),
            Int::Big(b) => (**b).clone(),
        }
    }

    /// The value as an i64, when it fits (always, for `Small`).
    pub fn to_i64(&self) -> Option<i64> {
        match self {
            Int::Small(i) => Some(*i),
            Int::Big(_) => None,
        }
    }

    pub fn to_i128(&self) -> Option<i128> {
        match self {
            Int::Small(i) => Some(*i as i128),
            Int::Big(b) => b.to_i128(),
        }
    }

    pub fn to_bigint(&self) -> BigInt {
        self.big()
    }

    /// The xs:integer lexical form, already whitespace-collapsed: an
    /// optional sign and digits.
    pub fn parse(s: &str) -> Option<Self> {
        if let Ok(i) = s.parse::<i64>() {
            return Some(Int::Small(i));
        }
        BigInt::parse(s).map(Int::from)
    }

    pub fn is_zero(&self) -> bool {
        matches!(self, Int::Small(0))
    }

    pub fn signum(&self) -> i32 {
        match self {
            Int::Small(i) => i.signum() as i32,
            Int::Big(b) => if b.is_negative() { -1 } else { 1 },
        }
    }

    pub fn is_negative(&self) -> bool {
        self.signum() < 0
    }

    pub fn add(&self, o: &Int) -> Int {
        if let (Int::Small(a), Int::Small(b)) = (self, o) {
            if let Some(s) = a.checked_add(*b) {
                return Int::Small(s);
            }
        }
        self.big().add(&o.big()).into()
    }

    pub fn sub(&self, o: &Int) -> Int {
        if let (Int::Small(a), Int::Small(b)) = (self, o) {
            if let Some(s) = a.checked_sub(*b) {
                return Int::Small(s);
            }
        }
        self.big().sub(&o.big()).into()
    }

    pub fn mul(&self, o: &Int) -> Int {
        if let (Int::Small(a), Int::Small(b)) = (self, o) {
            if let Some(s) = a.checked_mul(*b) {
                return Int::Small(s);
            }
        }
        self.big().mul(&o.big()).into()
    }

    /// (quotient truncated toward zero, remainder with the dividend's
    /// sign); None for a zero divisor.
    pub fn div_rem(&self, o: &Int) -> Option<(Int, Int)> {
        if let (Int::Small(a), Int::Small(b)) = (self, o) {
            if *b == 0 {
                return None;
            }
            if let (Some(q), Some(r)) = (a.checked_div(*b), a.checked_rem(*b)) {
                return Some((Int::Small(q), Int::Small(r)));
            }
        }
        let (q, r) = self.big().div_rem(&o.big())?;
        Some((q.into(), r.into()))
    }

    pub fn neg(&self) -> Int {
        match self {
            Int::Small(i) => match i.checked_neg() {
                Some(n) => Int::Small(n),
                None => self.big().neg().into(),
            },
            Int::Big(b) => b.neg().into(),
        }
    }

    pub fn abs(&self) -> Int {
        if self.is_negative() { self.neg() } else { self.clone() }
    }

    /// (floor(self / M), self - M × that), the remainder in 0..M, for M > 0.
    pub fn div_floor(&self, m: &Int) -> (Int, Int) {
        let (q, r) = self.div_rem(m).expect("a positive divisor");
        if r.is_negative() { (q.sub(&Int::from(1)), r.add(m)) } else { (q, r) }
    }

    /// self / M rounded to an integer, M > 0: an exact half toward
    /// positive infinity (fn:round), or to the even neighbour
    /// (HALF_EVEN, fn:round-half-to-even).
    pub fn div_round(&self, m: &Int, half_even: bool) -> Int {
        let (q, r) = self.div_floor(m);
        let twice = r.mul(&Int::from(2));
        let up = match twice.cmp(m) {
            std::cmp::Ordering::Greater => true,
            std::cmp::Ordering::Less => false,
            std::cmp::Ordering::Equal => !half_even || !q.div_floor(&Int::from(2)).1.is_zero(),
        };
        if up { q.add(&Int::from(1)) } else { q }
    }

    /// self^K, by squaring.
    pub fn pow(&self, mut k: u32) -> Int {
        let (mut base, mut acc) = (self.clone(), Int::from(1));
        while k > 0 {
            if k & 1 == 1 {
                acc = acc.mul(&base);
            }
            k >>= 1;
            if k > 0 {
                base = base.mul(&base);
            }
        }
        acc
    }

    /// 10^K.
    pub fn pow10(k: u32) -> Int {
        match 10i64.checked_pow(k) {
            Some(p) => Int::Small(p),
            None => {
                let mut b = BigInt::from_i128(1);
                let ten = BigInt::from_i128(10);
                for _ in 0..k {
                    b = b.mul(&ten);
                }
                b.into()
            }
        }
    }

    /// The nearest double.
    pub fn to_f64(&self) -> f64 {
        match self {
            Int::Small(i) => *i as f64,
            Int::Big(b) => b.to_f64(),
        }
    }

    /// The exact integer of a finite double, truncated toward zero
    /// (BigInt::from_f64_trunc); None for NaN and the infinities.
    pub fn from_f64_trunc(x: f64) -> Option<Int> {
        if !x.is_finite() {
            return None;
        }
        let t = x.trunc();
        if t.abs() < 9.223372036854775807e18 {
            return Some(Int::Small(t as i64));
        }
        BigInt::from_f64_trunc(t).map(Int::from)
    }
}

impl Ord for Int {
    fn cmp(&self, o: &Self) -> Ordering {
        match (self, o) {
            (Int::Small(a), Int::Small(b)) => a.cmp(b),
            _ => self.big().cmp(&o.big()),
        }
    }
}

impl PartialOrd for Int {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}

impl fmt::Display for Int {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Int::Small(i) => write!(f, "{i}"),
            Int::Big(b) => write!(f, "{b}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A small deterministic generator, so the cells need no crate.
    struct Lcg(u64);
    impl Lcg {
        fn next(&mut self) -> u64 {
            self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            self.0
        }
        fn i128(&mut self) -> i128 {
            let v = ((self.next() as u128) << 64 | self.next() as u128) as i128;
            // vary the magnitude, so short and long values both occur
            v >> (self.next() % 127)
        }
    }

    #[test]
    fn arithmetic_agrees_with_i128() {
        let mut g = Lcg(42);
        for _ in 0..20000 {
            let (a, b) = (g.i128() >> 2, g.i128() >> 2);
            let (x, y) = (BigInt::from_i128(a), BigInt::from_i128(b));
            assert_eq!(x.add(&y).to_i128(), Some(a + b), "{a} + {b}");
            assert_eq!(x.sub(&y).to_i128(), Some(a - b), "{a} - {b}");
            assert_eq!(x.cmp(&y), a.cmp(&b), "{a} cmp {b}");
            assert_eq!(x.to_string(), a.to_string());
            assert_eq!(BigInt::parse(&a.to_string()), Some(x.clone()));
            let (ha, hb) = (a >> 64, b >> 62);
            assert_eq!(BigInt::from_i128(ha).mul(&BigInt::from_i128(hb)).to_i128(), Some(ha * hb), "{ha} * {hb}");
            if b != 0 {
                let (q, r) = x.div_rem(&y).unwrap();
                assert_eq!((q.to_i128(), r.to_i128()), (Some(a / b), Some(a % b)), "{a} / {b}");
            }
        }
    }

    #[test]
    fn division_past_i128_inverts_multiplication() {
        let mut g = Lcg(7);
        for _ in 0..3000 {
            let parts: Vec<BigInt> = (0..3).map(|_| BigInt::from_i128(g.i128())).collect();
            let (a, b, c) = (&parts[0], &parts[1], &parts[2]);
            if b.is_zero() {
                continue;
            }
            // r with |r| < |b| and r's sign the dividend's
            let r = c.div_rem(b).unwrap().1;
            let r = if a.mul(b).is_negative() == r.is_negative() || r.is_zero() { r } else { r.neg() };
            let n = a.mul(b).add(&r);
            let (q, rem) = n.div_rem(b).unwrap();
            assert_eq!((q.clone(), rem.clone()), (a.clone(), r.clone()), "({a} * {b} + {r}) / {b}");
        }
    }

    #[test]
    fn int_is_normalised() {
        let max = Int::from(i64::MAX);
        let past = max.add(&Int::from(1));
        assert!(matches!(past, Int::Big(_)));
        assert_eq!(past.to_string(), "9223372036854775808");
        assert_eq!(past.sub(&Int::from(1)), max, "back inside i64 is Small again");
        assert!(matches!(past.sub(&Int::from(1)), Int::Small(_)));
        assert_eq!(Int::from(i64::MIN).neg().to_string(), "9223372036854775808");
        assert_eq!(Int::from(i64::MIN).div_rem(&Int::from(-1)).unwrap().0.to_string(), "9223372036854775808");
        assert_eq!(Int::parse("-1000000000000000000003").unwrap().to_string(), "-1000000000000000000003");
        assert_eq!(Int::parse("18446744073709551615").unwrap().cmp(&Int::from(100)), Ordering::Greater);
        assert_eq!(Int::pow10(21).to_string(), format!("1{}", "0".repeat(21)));
    }

    /// David, 2026-10-28: a double or float above 2^63 casts to xs:integer
    /// as its EXACT binary expansion. The values are QT4's arbiters,
    /// xs-double-006/-007 and xs-float-005/-006.
    #[test]
    fn a_double_past_2_63_casts_to_its_exact_binary_integer() {
        let d = |x: f64| Int::from_f64_trunc(x).unwrap().to_string();
        assert_eq!(d(-3.4028235E38), "-340282349999999991754788743781432688640");
        assert_eq!(d(3.4028235E38), "340282349999999991754788743781432688640");
        assert_eq!(d(-123e20), "-12300000000000001048576");
        assert_eq!(d(123e20), "12300000000000001048576");
        assert_eq!(d(1.234e16), "12340000000000000");
        assert_eq!(d(99999999.9999e0), "99999999");
        assert_eq!(d(-1e-20), "0");
        // floats, widened exactly to f64 first
        let f = |x: f32| Int::from_f64_trunc(x as f64).unwrap().to_string();
        assert_eq!(f(-3.4028235E38), "-340282346638528859811704183484516925440");
        assert_eq!(f(3.4028235E38), "340282346638528859811704183484516925440");
        assert_eq!(f(-123e20), "-12300000492793395937280");
        assert_eq!(f(1.234e16), "12340000460898304");
        assert_eq!(f(99999999.9999e0), "100000000");
        // the boundary: 2^63 itself is past i64, its neighbour below is not
        assert_eq!(d(9223372036854775808.0), "9223372036854775808");
        assert_eq!(d(-9223372036854775808.0), "-9223372036854775808");
        assert!(matches!(Int::from_f64_trunc(-9223372036854775808.0), Some(Int::Small(i64::MIN))));
        assert_eq!(d(f64::MAX).len(), 309);
        assert_eq!(Int::from_f64_trunc(f64::NAN), None);
        assert_eq!(Int::from_f64_trunc(f64::INFINITY), None);
    }

    /// The same rule where a cast reaches it: rt::cast's xs:integer from
    /// an xs:double, and from an xs:float through its exact widening.
    #[test]
    fn the_kernel_cast_gives_the_exact_binary_integer() {
        use crate::rt::{cast, AsItem, Item};
        use crate::value::AtomicValue;
        let to_int = |a: AtomicValue| match cast(vec![Item::Atomic(a)], AsItem::Integer).unwrap().pop() {
            Some(Item::Atomic(AtomicValue::Integer(i))) => i.to_string(),
            other => panic!("{other:?}"),
        };
        assert_eq!(to_int(AtomicValue::Double(-3.4028235E38)), "-340282349999999991754788743781432688640");
        assert_eq!(to_int(AtomicValue::Double(123e20)), "12300000000000001048576");
        assert_eq!(to_int(AtomicValue::Float(-3.4028235E38)), "-340282346638528859811704183484516925440");
        assert_eq!(to_int(AtomicValue::Float(123e20)), "12300000492793395937280");
        assert_eq!(to_int(AtomicValue::Float(99999999.9999)), "100000000");
        assert_eq!(to_int(AtomicValue::string("-1000000000000000000003")), "-1000000000000000000003");
    }

    #[test]
    fn to_f64_rounds_to_nearest() {
        assert_eq!(Int::parse("340282349999999991754788743781432688640").unwrap().to_f64(), 3.4028235E38);
        assert_eq!(Int::parse("9007199254740993").unwrap().to_f64(), 9007199254740992.0);
        assert_eq!(Int::parse("-1000000000000000000000").unwrap().to_f64(), -1e21);
    }
}
