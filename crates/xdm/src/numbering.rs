//! The numbering sequences XSLT 3.0 §12.4 (Number to String Conversion
//! Attributes) and F&O 3.1 §4.6.1 (fn:format-integer) leave to the
//! implementation, beside those both define: a declared table, each row a
//! sequence by the characters that count in it (cl plan-0732). A number its
//! sequence cannot express, and a token that starts none, are formatted with
//! the token `1', as both sections require.

/// Is C a decimal digit (Unicode category Nd)?
pub fn is_nd(c: char) -> bool {
    thread_local! {
        static ND: std::cell::OnceCell<std::rc::Rc<crate::regex::Compiled>> = const { std::cell::OnceCell::new() };
    }
    if c.is_ascii() {
        return c.is_ascii_digit();
    }
    ND.with(|nd| nd.get_or_init(|| crate::regex::compile(r"^\p{Nd}$", "").expect("a category class")).is_match(c.encode_utf8(&mut [0; 4])).unwrap_or(false))
}

/// The zero of C's decimal digit family: the start of its run of Nd
/// characters, counted in tens.
pub fn family_zero(c: char) -> Option<char> {
    if !is_nd(c) {
        return None;
    }
    let mut start = c as u32;
    while start > 0 && char::from_u32(start - 1).is_some_and(is_nd) {
        start -= 1;
    }
    let v = (c as u32 - start) % 10;
    char::from_u32(c as u32 - v)
}

/// The decimal digits ASCII in the family whose zero is ZERO.
pub fn in_family(ascii: &str, zero: char) -> String {
    ascii.chars().map(|c| if c.is_ascii_digit() { char::from_u32(zero as u32 + (c as u32 - '0' as u32)).unwrap_or(c) } else { c }).collect()
}

/// A sequence of single characters: its zero where Unicode has one, and the
/// runs of characters that count on from one another, each the first number
/// and character and how many.
struct Row {
    zero: Option<u32>,
    runs: &'static [(u128, u32, u128)],
}

const fn row(zero: Option<u32>, runs: &'static [(u128, u32, u128)]) -> Row {
    Row { zero, runs }
}

const ROWS: &[Row] = &[
    // circled, to 50: the two later blocks are Unicode 3.2's
    row(Some(0x24EA), &[(1, 0x2460, 20), (21, 0x3251, 15), (36, 0x32B1, 15)]),
    // in parentheses, and with a full stop
    row(None, &[(1, 0x2474, 20)]),
    row(Some(0x1F100), &[(1, 0x2488, 20)]),
    // negative circled; double circled
    row(Some(0x24FF), &[(1, 0x2776, 10), (11, 0x24EB, 10)]),
    row(None, &[(1, 0x24F5, 10)]),
    // circled sans-serif, and negative
    row(Some(0x1F10B), &[(1, 0x2780, 10)]),
    row(Some(0x1F10C), &[(1, 0x278A, 10)]),
    // with a comma
    row(Some(0x1F101), &[(1, 0x1F102, 9)]),
    // Roman numeral characters
    row(None, &[(1, 0x2160, 12)]),
    row(None, &[(1, 0x2170, 12)]),
    // ideographs in parentheses, and circled
    row(None, &[(1, 0x3220, 10)]),
    row(None, &[(1, 0x3280, 10)]),
    // Aegean, Coptic epact, Rumi, Brahmi, Sinhala archaic
    row(None, &[(1, 0x10107, 10)]),
    row(None, &[(1, 0x102E1, 10)]),
    row(None, &[(1, 0x10E60, 10)]),
    row(None, &[(1, 0x11052, 10)]),
    row(None, &[(1, 0x111E1, 10)]),
    // counting rods and Mende Kikakui: the next character is a ten, not 10
    row(None, &[(1, 0x1D360, 9)]),
    row(None, &[(1, 0x1E8C7, 9)]),
];

/// N in the sequence TOKEN starts, named by its zero or its one, where the
/// table has the sequence and the sequence has N.
pub fn sequence(n: u128, token: char) -> Option<String> {
    let t = token as u32;
    if t == 0x4E00 {
        return (1..10_000).contains(&n).then(|| ideographs(n));
    }
    let r = ROWS.iter().find(|r| r.zero == Some(t) || r.runs[0].1 == t)?;
    let code = if n == 0 { r.zero } else { r.runs.iter().find(|(first, _, count)| n >= *first && n - first < *count).map(|(first, start, _)| start + (n - first) as u32) };
    code.and_then(char::from_u32).map(String::from)
}

/// N (1 to 9999) in Japanese numerals: a one before a ten, a hundred or a
/// thousand is not written.
fn ideographs(mut n: u128) -> String {
    const DIGITS: [char; 10] = ['〇', '一', '二', '三', '四', '五', '六', '七', '八', '九'];
    let mut out = String::new();
    for (unit, mark) in [(1000, '千'), (100, '百'), (10, '十')] {
        let q = n / unit;
        if q > 1 {
            out.push(DIGITS[q as usize]);
        }
        if q > 0 {
            out.push(mark);
        }
        n %= unit;
    }
    if n > 0 {
        out.push(DIGITS[n as usize]);
    }
    out
}

/// N counted in ALPHABET: a, b, … z, aa, ab, …; the empty string for 0.
pub fn alphabetic(mut n: u128, alphabet: &[char]) -> String {
    let k = alphabet.len() as u128;
    let mut out = Vec::new();
    while n > 0 {
        out.push(alphabet[((n - 1) % k) as usize]);
        n = (n - 1) / k;
    }
    out.iter().rev().collect()
}

/// The letters of the Greek sequence that ALPHA starts, its final sigma among
/// them or not: xsl:number counts it (25 letters), fn:format-integer does not.
pub fn greek(alpha: char, final_sigma: bool) -> Option<Vec<char>> {
    let (from, to) = match alpha {
        'α' => (0x3B1, 0x3C9),
        // the capitals have no final form: U+03A2 is not assigned
        'Α' => (0x391, 0x3A9),
        _ => return None,
    };
    Some((from..=to).filter(|c| *c != 0x3A2 && (final_sigma || *c != 0x3C2)).filter_map(char::from_u32).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sequence_is_named_by_its_zero_or_its_one() {
        let s = |n, t| sequence(n, t).unwrap_or_else(|| "-".into());
        assert_eq!((s(0, '①'), s(20, '①'), s(21, '⓪'), s(50, '①'), s(51, '①')), ("⓪".into(), "⑳".into(), "㉑".into(), "㊿".into(), "-".into()));
        assert_eq!((s(10, '❶'), s(11, '❶'), s(20, '⓿'), s(21, '❶')), ("❿".into(), "⓫".into(), "⓴".into(), "-".into()));
        assert_eq!((s(0, '⑴'), s(20, '⑴'), s(0, '⒈'), s(9, '🄂'), s(0, '🄁'), s(10, '🄁')), ("-".into(), "⒇".into(), "🄀".into(), "🄊".into(), "🄁".into(), "-".into()));
        assert_eq!((s(12, 'Ⅰ'), s(9, '\u{1D360}'), s(10, '\u{1D360}')), ("Ⅻ".into(), "\u{1D368}".into(), "-".into()));
        assert_eq!((s(1, '一'), s(1110, '一'), s(2025, '一'), s(10_000, '一')), ("一".into(), "千百十".into(), "二千二十五".into(), "-".into()));
        assert_eq!((s(2, '②'), s(1, 'x')), ("-".into(), "-".into()));
    }

    /// No character is in two rows, so that a token names one sequence.
    #[test]
    fn the_rows_are_apart() {
        let mut seen = std::collections::HashSet::new();
        for r in ROWS {
            for c in r.zero.into_iter().chain(r.runs.iter().flat_map(|(_, start, n)| *start..start + *n as u32)) {
                assert!(char::from_u32(c).is_some() && seen.insert(c), "U+{c:04X}");
            }
            assert!(r.runs.windows(2).all(|w| w[0].0 + w[0].2 == w[1].0));
        }
    }

    #[test]
    fn digits_by_family() {
        assert_eq!((family_zero('٣'), family_zero('7'), family_zero('①')), (Some('٠'), Some('0'), None));
        assert_eq!(in_family("1,024", '٠'), "١,٠٢٤");
    }
}
