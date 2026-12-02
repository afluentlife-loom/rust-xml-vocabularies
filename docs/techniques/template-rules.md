# Choosing a template rule

<a id="pattern-backwards"></a>
## A pattern is matched from the node upwards

`match="chapter/section"` is defined by what it selects from above: the node
matches if it is in the result of evaluating the pattern's path somewhere over
it. Evaluating paths to find that out would be hopeless, so the pattern is
read from its last step. Is this node a `section`? Is its parent a `chapter`?
Most nodes are rejected by the first question.

A shape that cannot be read backwards safely, such as `(a|b)[1]`, is evaluated
by the definition.

### Prior art

Philip Wadler, "A formal semantics of patterns in XSLT", Markup Technologies
1999, <https://homepages.inf.ed.ac.uk/wadler/papers/xsl-semantics/xsl-semantics.pdf>,
gives both meanings, by selecting and by matching, for XSLT 1.0's patterns.
The rule implemented is XSLT 3.0 §5.5.3's
(<https://www.w3.org/TR/xslt-30/#pattern-semantics>).

### Where it is

- `crates/xpath-ir/src/xslt/pattern.rs`: `Pattern`, `PathPat`, `PStep`, `Generic`

### Measured

Once a pattern's step no longer looked at all the node's siblings in order to
test one of them, the transform stage of xsltmark's `patterns` case went from
24.7 ms to 0.83 ms, and that of `decoy` from 31.9 ms to 1.37 ms (cl
plan-0600, whose other repairs are in the same numbers).

<a id="rule-index"></a>
## Rules are filed by what they can match

A mode may have hundreds of rules and a node matches few of them. When the
stylesheet is compiled, each alternative of each rule is filed under what its
last step can match: an element's name, an attribute's name, a processing
instruction's target, a kind of node, or anything.

The rules are first sorted once, by XSLT's order of preference: import
precedence, then priority, then position in the stylesheet. So a rule's
position in the list is its rank. The lists that could concern a node, at most
three, are merged by position, and the first rule that matches is the one
XSLT would choose.

The filing may be too generous and is never too strict: each candidate's
pattern is still matched in full.

### Prior art

Choosing rules by indexing what their conditions test, instead of trying each
rule, is the idea of a discrimination network: Charles L. Forgy, "Rete: A fast
algorithm for the many pattern/many object pattern match problem", Artificial
Intelligence 19(1), 1982, <https://doi.org/10.1016/0004-3702(82)90020-0>. This
index is one level of such a network, and keeps no state between nodes. The
description of Saxon-HE 13 named in [README.md](README.md) was an input.

### Where it is

- `crates/xpath-ir/src/xslt/ir.rs`: `RuleIndex`, `Candidates`, `lists`
- `crates/xpath-ir/src/xslt/pattern.rs`: `Filing`, `filing`
- `crates/xpath-ir/src/xslt/exec.rs`: `apply_one`, `matches`

### Measured

Commit `ac18549`, cl plan-0645. On xsltmark's `patterns` without its two
positional rules, the transform went from 63.2 ms to 43.2 ms, with
serialization; libxslt's `xsltproc` was 1.61 times faster before and 1.13
after. In musicxml-tests-003, whose identity rule ranks below forty others, the
transform went from 23.99 to 3.98 ms. Doubling the number of rules with other
names no longer adds attempts per node. Every output was unchanged, byte for
byte.

<a id="sibling-positions"></a>
## Positions are counted once for each parent

`match="row[position() mod 2 = 0]"` asks for a node's position among its
siblings. Counting afresh for each row makes a table's cost grow with the
square of its length. The positions are counted once for each parent, kept for
the length of the transform, and looked up for each row. A constant position,
`row[6]`, needs no count at all: the walk stops at the sixth.

### Prior art

Keeping a function's results to avoid computing them again is memoisation:
Donald Michie, "'Memo' Functions and Machine Learning", Nature 218, 1968,
<https://doi.org/10.1038/218019a0>.

### Where it is

- `crates/xpath-ir/src/xslt/pattern.rs`: `siblings_select`
- `crates/xpath-ir/src/xslt/mod.rs`: `positions`
- `crates/xpath-ir/tests/positional_patterns_0630.rs`

### Measured

Over a source of 10,000 rows, the transform of xsltmark's `patterns` went from
1,052 ms and 25.9 GB allocated to 74 ms and 0.18 GB (cl plan-0630).
