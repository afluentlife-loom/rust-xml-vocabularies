# Reading XQuery and XPath

<a id="generated-grammar"></a>
## The grammar is the specification's

The XQuery reader has no hand-written grammar. The specification's productions
were extracted from the W3C's document into data (by the Common Lisp engine's
tools); a generator here turns that data into a Rust table, and one small
interpreter runs it. The production in the table has the specification's
number and name. A rule that the grammar only states in prose, such as how to
tell a comment from a division, is a named function beside the interpreter.

XQuery 4.0's draft grammar is a second table laid over the first.

### Prior art

Parsing expression grammars: Bryan Ford, "Parsing Expression Grammars: A
Recognition-Based Syntactic Foundation", POPL 2004,
<https://doi.org/10.1145/964001.964011>.

There is one deliberate difference. A parsing expression grammar tries
alternatives in order and takes the first that matches. The W3C's `|` has no
order, and taking the first would read `2.5` as `2`, so this interpreter takes
the longest match, and the first of equals.

### Where it is

- `crates/xquery-parser/src/gen.rs`: `generate`, `compile_class`
- `crates/xquery-parser/src/grammar31.rs`: `PRODUCTIONS`
- `crates/xquery-parser/src/peg.rs`: `Memo`
- `crates/xquery-parser/src/notes.rs`: `production_lexical`

### Measured

A test writes the table again from the grammar data and compares it with the
committed file, so the table cannot be edited by hand
(`crates/xquery-parser/tests/grammar.rs`).

<a id="memoised-descent"></a>
## Each production is tried once at each place

Reading by trial and error can take exponential time, because the same
production may be tried at the same place by many different routes. The reader
keeps each result under the production and the position, so the second attempt
is a lookup.

### Prior art

Packrat parsing: Bryan Ford, "Packrat Parsing: Simple, Powerful, Lazy, Linear
Time", ICFP 2002, <https://doi.org/10.1145/581478.581483>.

### Where it is

- `crates/xquery-parser/src/peg.rs`: `Memo`, `match_production`

### Measured

Not compared with a reader without the memory.

<a id="two-readers"></a>
## Two readers check each other

XPath alone has a second reader, written by hand as a scanner and a recursive
descent. It is what a host's `XPath` and the `weft xpath` command use. The two
have nothing in common but the IR they produce, so a mistake in one shows as a
difference.

### Prior art

Running independent implementations on the same input and comparing them is
differential testing. Xuejun Yang, Yang Chen, Eric Eide and John Regehr,
"Finding and Understanding Bugs in C Compilers", PLDI 2011,
<https://doi.org/10.1145/1993498.1993532>, is the well-known demonstration.

### Where it is

- `crates/xpath-parse/src/grammar.rs`: `MAX_DEPTH`
- `crates/xpath-parse/src/lex.rs`: `base_tokens`, `fixup`
- `crates/xpath-ir/tests/xpath_parity.rs`: `SAME_FLOOR`, `UNIVERSE_SAME_FLOOR`

### Measured

Over the 28,011 expressions of the XPath 3.1 cases the engine passes, the
generated reader's IR is the engine's on 28,010, node for node. The one
difference is an expression that the W3C's test accepts either way.
