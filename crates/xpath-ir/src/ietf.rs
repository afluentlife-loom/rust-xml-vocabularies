//! fn:parse-ietf-date (F&O 3.1 §9.9.1), the CL engine's scanner
//! (src/fn/datetime.lisp %IETF-COMPONENTS) over the function's grammar,
//! case ignored, writing an xs:dateTime lexical form whose validity is the
//! kernel's cast's — either refusal FORG0010.

const DAYNAMES: [&str; 14] = ["monday", "tuesday", "wednesday", "thursday", "friday", "saturday", "sunday", "mon", "tue", "wed", "thu", "fri", "sat", "sun"];
const MONTHNAMES: [&str; 12] = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"];
const TZNAMES: [(&str, i32); 11] = [("utc", 0), ("ut", 0), ("gmt", 0), ("est", -300), ("edt", -240), ("cst", -360), ("cdt", -300), ("mst", -420), ("mdt", -360), ("pst", -480), ("pdt", -420)];

struct Scan {
    t: Vec<char>,
    p: usize,
}

impl Scan {
    fn peek(&self) -> Option<char> {
        self.t.get(self.p).copied()
    }

    fn space(&mut self) -> bool {
        let start = self.p;
        while matches!(self.peek(), Some('\t' | '\n' | '\r' | ' ')) {
            self.p += 1;
        }
        self.p > start
    }

    fn literal(&mut self, w: &str) -> bool {
        let n = w.chars().count();
        if self.p + n <= self.t.len() && self.t[self.p..self.p + n].iter().collect::<String>().to_lowercase() == w {
            self.p += n;
            return true;
        }
        false
    }

    fn one_of(&mut self, ws: &[&str]) -> Option<usize> {
        ws.iter().position(|w| self.literal(w))
    }

    fn digits(&mut self, min: usize, max: usize) -> Option<String> {
        let start = self.p;
        let mut end = start;
        while end < self.t.len() && self.t[end].is_ascii_digit() {
            end += 1;
        }
        if (min..=max).contains(&(end - start)) {
            self.p = end;
            Some(self.t[start..end].iter().collect())
        } else {
            None
        }
    }

    fn dsep(&mut self) -> bool {
        let space = self.space();
        if self.literal("-") {
            self.space();
            true
        } else {
            space
        }
    }

    fn year(&mut self) -> Option<i64> {
        let y = self.digits(2, 4)?;
        match y.len() {
            2 => Some(1900 + y.parse::<i64>().ok()?),
            4 => y.parse().ok(),
            _ => None,
        }
    }

    fn tzoffset(&mut self) -> Option<String> {
        let sign = if self.literal("+") {
            "+"
        } else if self.literal("-") {
            "-"
        } else {
            return None;
        };
        let run = self.digits(1, 4)?;
        let (h, m) = if run.len() <= 2 && self.literal(":") {
            (run.clone(), self.digits(2, 2).unwrap_or_else(|| "0".into()))
        } else {
            match run.len() {
                1 | 2 => (run.clone(), "0".into()),
                3 => (run[..1].to_string(), run[1..].to_string()),
                _ => (run[..2].to_string(), run[2..].to_string()),
            }
        };
        Some(format!("{sign}{:02}:{:02}", h.parse::<u32>().ok()?, m.parse::<u32>().ok()?))
    }

    fn tzname(&mut self) -> Option<String> {
        let names: Vec<&str> = TZNAMES.iter().map(|(n, _)| *n).collect();
        let i = self.one_of(&names)?;
        let m = TZNAMES[i].1;
        Some(format!("{}{:02}:{:02}", if m < 0 { "-" } else { "+" }, m.abs() / 60, m.abs() % 60))
    }

    fn timezone(&mut self) -> Option<String> {
        if let Some(t) = self.tzname() {
            return Some(t);
        }
        let offset = self.tzoffset()?;
        let save = self.p;
        self.space();
        let named = self.literal("(") && {
            self.space();
            self.tzname().is_some()
        } && {
            self.space();
            self.literal(")")
        };
        if !named {
            self.p = save;
        }
        Some(offset)
    }

    fn time(&mut self) -> Option<(u32, u32, String, String)> {
        let h = self.digits(1, 2)?;
        if !self.literal(":") {
            return None;
        }
        let m = self.digits(2, 2)?;
        let mut s = "00".to_string();
        if self.literal(":") {
            s = self.digits(2, 2)?;
            if self.peek() == Some('.') && self.t.get(self.p + 1).is_some_and(|c| c.is_ascii_digit()) {
                self.p += 1;
                s = format!("{s}.{}", self.digits(1, usize::MAX)?);
            }
        }
        let save = self.p;
        self.space();
        let tz = match self.timezone() {
            Some(t) => t,
            None => {
                self.p = save;
                "+00:00".into()
            }
        };
        Some((h.parse().ok()?, m.parse().ok()?, s, tz))
    }

    fn date_part(&mut self) -> Option<(i64, usize, u32, (u32, u32, String, String))> {
        if self.peek().is_some_and(|c| c.is_ascii_digit()) {
            let d = self.digits(1, 2)?;
            if !self.dsep() {
                return None;
            }
            let mo = self.one_of(&MONTHNAMES)?;
            if !self.dsep() {
                return None;
            }
            let y = self.year()?;
            if !self.space() {
                return None;
            }
            let t = self.time()?;
            Some((y, mo + 1, d.parse().ok()?, t))
        } else {
            let mo = self.one_of(&MONTHNAMES)?;
            if !self.dsep() {
                return None;
            }
            let d = self.digits(1, 2)?;
            if !self.space() {
                return None;
            }
            let t = self.time()?;
            if !self.space() {
                return None;
            }
            let y = self.year()?;
            Some((y, mo + 1, d.parse().ok()?, t))
        }
    }
}

/// The input as an xs:dateTime lexical form, None when it does not match
/// the grammar.
pub fn components(s: &str) -> Option<String> {
    let mut sc = Scan { t: s.chars().collect(), p: 0 };
    sc.space();
    if sc.one_of(&DAYNAMES).is_some() {
        sc.literal(",");
        if !sc.space() {
            return None;
        }
    }
    let (y, mo, d, (hh, mm, ss, tz)) = sc.date_part()?;
    sc.space();
    if sc.p != sc.t.len() {
        return None;
    }
    Some(format!("{y:04}-{mo:02}-{d:02}T{hh:02}:{mm:02}:{ss}{tz}"))
}

#[cfg(test)]
mod tests {
    use super::components;

    #[test]
    fn the_sections_examples() {
        assert_eq!(components("Wed, 06 Jun 1994 07:29:35 GMT").as_deref(), Some("1994-06-06T07:29:35+00:00"));
        assert_eq!(components("Wed, 6 Jun 94 07:29:35 GMT").as_deref(), Some("1994-06-06T07:29:35+00:00"));
        assert_eq!(components("Wed Jun 06 11:54:45 EST 2013").as_deref(), Some("2013-06-06T11:54:45-05:00"));
        assert_eq!(components("Sunday, 06-Nov-94 08:49:37 GMT").as_deref(), Some("1994-11-06T08:49:37+00:00"));
        assert_eq!(components("Wed, 6 Jun 94 07:29:35 +0500").as_deref(), Some("1994-06-06T07:29:35+05:00"));
        assert_eq!(components("Wed, 6 Jun 94 07:29"), Some("1994-06-06T07:29:00+00:00".into()));
        assert_eq!(components("Wed, 6 Jun 94"), None);
    }
}
