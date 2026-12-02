# Deep input and endless recursion

A program that recurses once for each level of its input dies when the input
is deep enough, and a Rust program that overflows its stack is killed: there
is no exception to catch. A library in somebody else's process must not do
that to its host.

<a id="worklists"></a>
## A tree walk keeps its own stack

Every walk over a document (the descendant axis, string values, copying,
serializing, `deep-equal`) keeps the nodes it still has to visit in a list
of its own, on the heap. The order of the visits is the recursion's.

The first 256 entries sit in place in the walker's own frame, so a document no
deeper than that allocates nothing extra.

### Prior art

Replacing recursion by an explicit stack is textbook. Seen as a program
transformation it is to make the continuation explicit and then
defunctionalize it: Olivier Danvy and Lasse R. Nielsen, "Defunctionalization
at Work", PPDP 2001, <https://doi.org/10.1145/773184.773202>.

### Where it is

- `crates/xdm/src/pending.rs`: `Pending`, `INLINE`
- `crates/xdm/src/tree.rs`: `descendants`, `walk`
- `crates/xpath-ir/tests/tree_walkers_0637.rs`

### Measured

Before, a source nested between 12,413 and 104,336 deep, depending on the
operation, ended the process natively, and one 2,282 deep could trap in node.
After, 1,000,000 levels are walked in all three targets. The benchmark's 131
cases allocated exactly what they had, and the geometric mean of their
instruction counts was 0.9997 of the base's (cl plan-0637).

Not everything is linear in the depth. `in-scope-prefixes()` asked at every
element of a deep chain still walks up from each:
[ADMISSION.md](../../ADMISSION.md) has the open item.

<a id="recursion-bound"></a>
## A recursion that will not end is an error

A stylesheet can recurse for ever on its own. At each call that can recurse
(a template, the built-in rule, a stylesheet function, a function item) the
evaluator looks at how much of the thread's stack is left, and under 256 KB
refuses the call with `XPDY0130`, the code XPath gives to a limit of the
implementation. The stylesheet can catch it with `xsl:try`, and the host's
process lives.

WebAssembly cannot see its stack, so there the bound is a number of calls: 350
by default, set by the host if it knows better.

### Prior art

The depth limits of other processors, such as libxslt's `xsltMaxDepth`, are
the common practice. Measuring the stack instead of counting calls lets the
bound follow the real cost of a call.

### Where it is

- `crates/xpath-ir/src/ctx.rs`: `Recursion`, `RECURSION_STACK_RESERVE`, `RECURSION_STACK`, `RECURSION_DEPTH`
- `crates/xdm/src/host.rs`: `stack_low`, `PAGE_RECURSION`, `recursion_bound`
- `crates/xpath-ir/tests/recursion_bound_0627.rs`

### Measured

On node's default stack, the deepest chain of stylesheet function calls that
still answered was 446; 350 leaves a fifth. Two real inputs had been killing
the process and are refused since: a benchmark case, and one of the W3C's own
tests (cl plan-0627).
