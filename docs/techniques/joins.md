# Joins

In `//person[@id = $sales/buyer/@person]`, each person is compared with each
buyer. Written plainly that is one loop inside another. A database would call
it a join and would not run it that way, and neither does the port when it can
tell that the answer, and any error, will be the same.

The description of Saxon-HE 13 named in [README.md](README.md) was an input to
this page's techniques; the algorithms are the databases', as cited.

<a id="hoisting"></a>
## One side is evaluated once

A comparison in a predicate often has a side that does not read the current
item. That side is evaluated once for the step, for all the nodes the step
starts from, not once for each item. This helps on its own, and the two joins
below need it.

### Prior art

Loop-invariant code motion; see [plans.md](plans.md#one-evaluation).

### Where it is

- `crates/xpath-ir/src/eval.rs`: `Hoisted`, `side`, `compare_each`

### Measured

See [the hash join](#hash-join). It has to be done for the step and not for
each filter: the benchmark's paths filter one child of each parent
(`open_auction/initial[…]`), where sharing within a single filter saves
nothing (cl plan-0645).

<a id="hash-join"></a>
## Equality: a hash join

For `=` on strings, the values of the side that does depend on the item are
put in a hash table, each with the positions of the items that have it. The
other side's values are then looked up. The table is kept for the next
evaluation of the same predicate over the same items, so a loop around the
path pays to build it once.

XPath's `=` makes this more delicate than in a database. It is true if *any*
pair matches, and its meaning depends on the types. So the table is used only
when:

- every value is a string or untyped, and both compare as strings. Under a
  collation, the key is the collation's sort key, and equal strings are those
  with equal keys;
- the side in the table reads nothing but the item;
- there are at least 16 items; and
- the comparison is XPath 3.1's, not a draft's.

Otherwise the pairs are compared one by one. An error while the table is being
built also sends the step back to the loop, which raises the error at the
place it always did.

### Prior art

David J. DeWitt, Randy H. Katz, Frank Olken, Leonard D. Shapiro, Michael
Stonebraker and David Wood, "Implementation techniques for main memory
database systems", SIGMOD 1984, <https://doi.org/10.1145/602259.602261>; the
survey is Goetz Graefe, "Query evaluation techniques for large databases", ACM
Computing Surveys 25(2), 1993, <https://doi.org/10.1145/152610.152611>.

Recognising joins in an XQuery compiler: Christopher Ré, Jérôme Siméon and
Mary Fernández, "A Complete and Efficient Algebraic Compiler for XQuery", ICDE
2006, <https://doi.org/10.1109/ICDE.2006.6>. The port has no algebra: it
recognises the one shape above while evaluating.

Sort keys are Unicode's: UTS #10, *Unicode Collation Algorithm*, §7.3 "Form
Sort Keys", <https://www.unicode.org/reports/tr10/>.

### Where it is

- `crates/xpath-ir/src/eval.rs`: `join`, `join_table`, `JoinIndex`, `JoinTable`, `JOIN_MIN`, `Joins`
- `crates/xdm/src/collation.rs`: `sort_key`
- `crates/xpath-ir/tests/comparisons_0645.rs`

### Measured

XMark's join queries over a 4 MB source, end to end, commit `ac18549` (cl
plan-0645). These are all the repairs of this page together:

| case | before | after | against Saxon-HE 13.0, before | after |
|---|---:|---:|---:|---:|
| q8 | 126.66 ms | 21.50 ms | 2.63 | 0.45 |
| q9 | 157.42 ms | 23.39 ms | 2.79 | 0.41 |
| q11 | 246.36 ms | 71.68 ms | 3.42 | 1.00 |
| q12 | 62.26 ms | 26.58 ms | 2.02 | 0.86 |

Under a declared collation, doubling both sides made the work 3.83 times
larger before the sort-key table and 2.05 times after (cl plan-0666).

<a id="sorted-join"></a>
## Order: a sorted side

For `<`, `<=`, `>` and `>=` on numbers, one side is sorted once and each value
of the other is placed by binary search: everything on one side of that point
matches. The keys must be all `xs:double` or all `xs:integer`. Integers are
compared exactly, never through a double, so keys past 2⁵³ stay distinct. A
NaN matches nothing and is left out.

When each side has several numbers and only the yes or no is wanted, no table
is needed: some pair has `a < b` exactly when the smallest `a` is below the
largest `b`.

### Prior art

Sorting to join is as old as relational databases: Mike W. Blasgen and Kapali
P. Eswaran, "Storage and access in relational data bases", IBM Systems Journal
16(4), 1977, <https://doi.org/10.1147/sj.164.0363>.

### Where it is

- `crates/xpath-ir/src/eval.rs`: `JoinTable`, `Doubles`, `Integers`
- `crates/xdm/src/rt.rs`: `by_extremes`

### Measured

q11 and q12 in the table above. For integer keys, doubling both sides made the
work 3.92 times larger before and 2.03 after (cl plan-0666).
