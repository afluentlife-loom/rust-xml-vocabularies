# Regular expressions

<a id="translation"></a>
## XPath's dialect is translated

XPath's regular expressions and those of Rust's libraries look alike and
differ in many small ways. XPath has character class subtraction
(`[a-z-[aeiou]]`) and the XML name classes `\i` and `\c`; it has no `\b` and no
inline flags; `.` excludes a carriage return; and the `i` flag must not affect
`\p{Lu}`.

So a pattern is first parsed by XPath's own grammar, which refuses what XPath
refuses (`FORX0002`), and then written out again in the library's syntax with
nothing left to a default. Every literal is an escape or a class, and every
flag is spelled out.

### Prior art

None in particular: it is a small compiler from one notation to another. The
dialect is F&O 3.1 §5.6's
(<https://www.w3.org/TR/xpath-functions-31/#regex-syntax>).

### Where it is

- `crates/xdm/src/regex.rs`: `translate`, `compile`, `Compiled`

### Measured

By its answers, as part of the XPath 3.1 cases ([testing.md](../testing.md)).
One case of the W3C's suite, `fn-matches-50`, fails for a known reason: the
library keeps what a group captured in an earlier turn of a loop, where XPath
says it is forgotten (cl plan-0666).

<a id="automaton"></a>
## Matching in linear time where possible

A pattern without a back-reference is matched by a finite automaton, in time
proportional to the text whatever the pattern. A back-reference (`(a+)\1`)
cannot be matched so, and such a pattern goes to a backtracking matcher, which
can be slow on a hostile pattern.

Both matchers are the [fancy-regex](https://docs.rs/fancy-regex/) crate's and,
under it, the [regex-automata](https://docs.rs/regex-automata/) crate's. The
port chooses nothing except to leave a pattern alone when it has no need of
the second.

### Prior art

Ken Thompson, "Regular Expression Search Algorithm", Communications of the ACM
11(6), 1968, <https://doi.org/10.1145/363347.363387>; explained for today's
programmers by Russ Cox, "Regular Expression Matching Can Be Simple And Fast",
2007, <https://swtch.com/~rsc/regexp/regexp1.html>.

### Where it is

- `crates/xdm/src/regex.rs`: `has_backrefs`, `Regex`

### Measured

`matches($s, '^(a+)+$')`, where `$s` is `n` letters `a` and then an `x`, is the
usual trap for a backtracking matcher, whose time doubles with each letter.
The whole `weft` process took 2 ms at n = 26, 3 ms at 10,000 and 37 ms at
100,000 (an x86-64 Linux host, commit `f54b50c`, 2026-12-02).
