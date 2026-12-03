//! The lexical pieces the hand-written parsers share: a cursor over a value,
//! SVG's wsp and comma-wsp, and the three spellings of a number the copy
//! gives (each consumed longest-match, as §8.3.9 and §7.6 say of theirs).
//! The cursor also holds the mode (`strict_readings`) and the readings
//! taken so far ([`Scan::read`]), so each reading is one branch where SVG
//! 1.1's grammar would refuse.
//!
//! A NON-FINITE NUMBER (decision 442). None of the copy's number grammars
//! has a bound, so "1e400" (or a 310-digit integer in a style sheet)
//! matches; read as an f64 it is an infinity, which no renderer can use.
//! Every number the hand-written parsers read is made in one place,
//! [`Scan`]'s `value', which refuses one: a [`SyntaxError`] at the number's
//! first byte, expected "a finite number" — F.2's "an attribute or property
//! value which is not permissible according to this specification", the
//! same in both modes (it is not a reading). Only overflow makes one: an
//! underflow ("1e-400") reads as 0. Path data has its own rule (decision
//! 427, [`crate::path`]).

use crate::{Read, Reading, SyntaxError, Warning};

pub(crate) struct Scan<'a> {
    s: &'a [u8],
    pub pos: usize,
    strict: bool,
    warnings: Vec<Warning>,
}

/// wsp ::= (#x20 | #x9 | #xD | #xA) — §7.6, §8.3.9, §4.2's list-of-Ts.
pub(crate) fn is_wsp(b: u8) -> bool {
    matches!(b, b' ' | b'\t' | b'\r' | b'\n')
}

impl<'a> Scan<'a> {
    pub fn new(s: &'a str, strict_readings: bool) -> Scan<'a> {
        Scan { s: s.as_bytes(), pos: 0, strict: strict_readings, warnings: Vec::new() }
    }

    pub fn strict(&self) -> bool {
        self.strict
    }

    /// Take READING at OFFSET, unless strict: true (and reported) when taken.
    pub fn read(&mut self, reading: Reading, offset: usize) -> bool {
        if !self.strict {
            self.warnings.push(Warning { offset, reading });
        }
        !self.strict
    }

    /// VALUE, read, with the readings taken.
    pub fn finish<T>(self, value: T) -> Read<T> {
        Read { value, warnings: self.warnings }
    }

    /// White space before an attribute value: read past (SVG 2 §4.2's CSS
    /// parse), unless strict.
    pub fn lead(&mut self) {
        if self.peek().map_or(false, is_wsp) && self.read(Reading::WhiteSpaceAroundValue, self.pos) {
            self.skip_wsp();
        }
    }

    /// White space ending an attribute value (all that is left): read past,
    /// unless strict.
    pub fn trail(&mut self) {
        if !self.at_end() && self.rest().iter().all(|&b| is_wsp(b)) && self.read(Reading::WhiteSpaceAroundValue, self.pos) {
            self.pos = self.s.len();
        }
    }

    pub fn peek(&self) -> Option<u8> {
        self.s.get(self.pos).copied()
    }

    pub fn at_end(&self) -> bool {
        self.pos >= self.s.len()
    }

    pub fn rest(&self) -> &'a [u8] {
        &self.s[self.pos.min(self.s.len())..]
    }

    pub fn slice(&self, from: usize, to: usize) -> &'a str {
        std::str::from_utf8(&self.s[from..to]).expect("a slice at ASCII boundaries")
    }

    pub fn err(&self, expected: &'static str) -> SyntaxError {
        SyntaxError { offset: self.pos, expected }
    }

    pub fn eat(&mut self, b: u8) -> bool {
        if self.peek() == Some(b) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    /// LIT here, exactly.
    pub fn eat_lit(&mut self, lit: &str) -> bool {
        if self.rest().starts_with(lit.as_bytes()) {
            self.pos += lit.len();
            true
        } else {
            false
        }
    }

    /// LIT here, ASCII case-insensitively.
    pub fn eat_ci(&mut self, lit: &str) -> bool {
        let r = self.rest();
        if r.len() >= lit.len() && r[..lit.len()].eq_ignore_ascii_case(lit.as_bytes()) {
            self.pos += lit.len();
            true
        } else {
            false
        }
    }

    /// wsp*
    pub fn skip_wsp(&mut self) {
        while self.peek().map_or(false, is_wsp) {
            self.pos += 1;
        }
    }

    /// comma-wsp ::= (wsp+ comma? wsp*) | (comma wsp*)
    pub fn comma_wsp(&mut self) -> bool {
        let start = self.pos;
        self.skip_wsp();
        if self.pos > start {
            self.eat(b',');
            self.skip_wsp();
            true
        } else if self.eat(b',') {
            self.skip_wsp();
            true
        } else {
            false
        }
    }

    /// Whether a number (§8.3.9's, so a sign, a digit or a point) can begin here.
    pub fn at_number(&self) -> bool {
        self.peek().map_or(false, |b| b.is_ascii_digit() || matches!(b, b'+' | b'-' | b'.'))
    }

    fn digits(&mut self) -> usize {
        let start = self.pos;
        while self.peek().map_or(false, |b| b.is_ascii_digit()) {
            self.pos += 1;
        }
        self.pos - start
    }

    fn sign(&mut self) {
        let _ = self.eat(b'+') || self.eat(b'-');
    }

    /// [eE] sign? digit-sequence, all or nothing.
    fn exponent(&mut self) -> bool {
        let start = self.pos;
        if self.eat(b'e') || self.eat(b'E') {
            self.sign();
            if self.digits() > 0 {
                return true;
            }
        }
        self.pos = start;
        false
    }

    /// The number matched from START, refused when not finite (decision
    /// 442).
    fn value(&self, start: usize) -> Result<f64, SyntaxError> {
        let v: f64 = self.slice(start, self.pos).parse().expect("a number the grammar matched");
        if v.is_finite() {
            Ok(v)
        } else {
            Err(SyntaxError { offset: start, expected: "a finite number" })
        }
    }

    /// §7.6's and §8.3.9's `number': sign? integer-constant | sign?
    /// floating-point-constant, longest match — so "5." and "1.e3" are
    /// numbers, "0.6.5" is 0.6 then .5.
    pub fn bnf_number(&mut self) -> Result<Option<f64>, SyntaxError> {
        let start = self.pos;
        self.sign();
        let int = self.digits();
        if self.eat(b'.') {
            let frac = self.digits();
            if int == 0 && frac == 0 {
                self.pos = start;
                return Ok(None);
            }
        } else if int == 0 {
            self.pos = start;
            return Ok(None);
        }
        self.exponent();
        self.value(start).map(Some)
    }

    /// §4.2's `number' in an SVG attribute: integer ([Ee] integer)? |
    /// [+-]? [0-9]* "." [0-9]+ ([Ee] integer)? — a decimal point needs a
    /// digit after it, so strictly "5." is the number 5 and a stray ".".
    /// By default a point after an integer with no digit after it is read
    /// ([`Reading::TrailingDecimalPoint`]): "5." 5, "1.e3" 1000.
    pub fn attr_number(&mut self) -> Result<Option<f64>, SyntaxError> {
        let start = self.pos;
        self.sign();
        let int = self.digits();
        let after_int = self.pos;
        if self.eat(b'.') && self.digits() == 0 && (int == 0 || !self.read(Reading::TrailingDecimalPoint, after_int)) {
            self.pos = after_int;
        }
        if self.pos == after_int && int == 0 {
            self.pos = start;
            return Ok(None);
        }
        self.exponent();
        self.value(start).map(Some)
    }

    /// SVG 1.1 §4.2's `number' in a style sheet: integer | [+-]? [0-9]* "." [0-9]+
    /// (CSS2 §4.3.1; no exponent).
    pub fn css_number(&mut self) -> Result<Option<f64>, SyntaxError> {
        let start = self.pos;
        self.sign();
        let int = self.digits();
        let after_int = self.pos;
        if self.eat(b'.') && self.digits() == 0 {
            self.pos = after_int;
        }
        if self.pos == after_int && int == 0 {
            self.pos = start;
            return Ok(None);
        }
        self.value(start).map(Some)
    }

    /// §4.2's `integer': [+-]? [0-9]+
    pub fn integer(&mut self) -> Option<i64> {
        let start = self.pos;
        self.sign();
        if self.digits() == 0 {
            self.pos = start;
            return None;
        }
        // beyond i64 saturates: F.4 clamps colour components anyway
        Some(self.slice(start, self.pos).parse().unwrap_or(if self.s[start] == b'-' { i64::MIN } else { i64::MAX }))
    }

    /// The value must end here.
    pub fn end(&self, expected: &'static str) -> Result<(), SyntaxError> {
        if self.at_end() {
            Ok(())
        } else {
            Err(self.err(expected))
        }
    }
}
