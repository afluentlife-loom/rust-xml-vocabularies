# Plans: compile once, evaluate many times

<a id="pipeline"></a>
## The pipeline

Text becomes an answer in three steps.

1. A **reader** turns the text into the *IR*, a small tree of named forms that
   says exactly what was written. It is the Common Lisp engine's own IR, and
   can be written out as JSON and read back unchanged, so the two
   implementations can be compared before anything is evaluated.
2. The **planner** turns the IR into a plan. Names are resolved to functions,
   prefixes to namespaces and variables to slots; each step gets its axis and
   test; parts with a constant value are evaluated and kept.
3. The **evaluator** is one function with one `match` over the plan's
   variants. It calls the kernel (`crates/xdm`) for what XPath's operations
   mean.

XSLT and XQuery add forms of their own to the same plan. A stylesheet's
instructions are a second tree whose expressions are plans.

There is no bytecode and no machine code: the evaluator walks the tree.

### Prior art

This is the ordinary structure of a definitional interpreter over a compiled
tree: John C. Reynolds, "Definitional Interpreters for Higher-Order
Programming Languages", ACM 1972, <https://doi.org/10.1145/800194.805852>.

### Where it is

- `crates/xpath-ir/src/ir.rs`: `Ir`, `XPATH_IR_HEADS`
- `crates/xpath-ir/src/plan.rs`: `Plan`, `Expr`, `compile`, `Frozen`
- `crates/xpath-ir/src/eval.rs`: `eval`
- `crates/xpath-ir/src/xslt/ir.rs`: `Instr`, `Stylesheet`
- `crates/xpath-ir/src/xslt/compile.rs`: `compile_text`

### Measured

Compiling a stylesheet takes 0.452 times Saxon-HE 13.0's time, as the
geometric mean of 89 cases (commit `f54b50c`;
[performance.md](../performance.md)). Saxon's compiler does work that this one
does not, so the ratio is of time, not of like for like.

<a id="slots"></a>
## Variables are slots

A variable bound in an expression is a position in its function's frame,
decided when the plan is made. Reading one is an index into an array, with no
name lookup. A variable that an inline function takes from outside is copied
into the function item when the item is made.

### Prior art

Replacing a name by its position is N. G. de Bruijn's, "Lambda calculus
notation with nameless dummies", 1972,
<https://doi.org/10.1016/1385-7258(72)90034-0>.

### Where it is

- `crates/xpath-ir/src/ctx.rs`: `Frame`, `Cx`
- `crates/xpath-ir/src/plan.rs`: `Local`, `Captured`, `Global`

### Measured

Not compared with a lookup by name. What remains is known: reading a variable
copies its whole sequence where no shortcut applies. In the slow cases that
were sampled this was at most 28.2% of the bytes allocated (cl plan-0615), so
it stays until a case needs it ([ADMISSION.md](../../ADMISSION.md)).

<a id="defunctionalized"></a>
## Function items are numbers

A function item is a number and the values it captured: a low number is a row
of the function table, a high one is an inline function or a partial
application of this evaluation. There is no Rust closure in a value, so values
can be compared and printed, and the plan stays plain data that threads can
share.

### Prior art

Defunctionalization is John C. Reynolds's, in the same 1972 paper. Olivier
Danvy and Lasse R. Nielsen, "Defunctionalization at Work", PPDP 2001,
<https://doi.org/10.1145/773184.773202>, shows its reach.

### Where it is

- `crates/xpath-ir/src/ctx.rs`: `CLOSURE_BASE`, `Dyn`, `closures`
- `crates/xdm-generated/src/function_table.rs`: `FUNCTION_TABLE`

### Measured

Not a speed choice, and not measured as one.

<a id="one-evaluation"></a>
## Evaluate once what cannot change

Inside a predicate, a part that does not read the current item has one value
for the whole step. It is evaluated once, and only if there is an item to ask
it of. A predicate that is a constant number takes that item without looking
at the others, and a path that is only asked whether it selects anything stops
at the first node.

Each shortcut is taken only where the answer, and the error when there is one,
is what evaluating item by item would give.

### Prior art

Loop-invariant code motion, a standard compiler optimisation: Alfred V. Aho,
Monica S. Lam, Ravi Sethi and Jeffrey D. Ullman, *Compilers: Principles,
Techniques, and Tools*, 2nd edition, 2006, chapter 9.

### Where it is

- `crates/xpath-ir/src/eval.rs`: `apply_preds_in`, `uses_focus`, `node_path_exists`, `Hoisted`

### Measured

Over the benchmark cases where the port and the engine agree, the port's
transform time against the engine's went from 0.449 to 0.229 as a geometric
mean when these and five other repairs landed together, and its worst case
from 4,952 times the engine's time to 1.38 times (cl plan-0600). The engine has
itself become faster since.
