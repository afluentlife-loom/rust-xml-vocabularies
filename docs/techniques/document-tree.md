# The document tree

<a id="arena"></a>
## A document is one array

A parsed or constructed document is a single growable array of node records.
Record 0 is the document node; the rest are added in document order, an
element's attributes straight after it and before its children. A node is the
document and an index into the array.

Three of XPath's questions become integer questions. Two nodes are the same
node when their indexes are equal; one comes before another when its index is
smaller; and a path's result is put in document order by sorting integers.

### Prior art

- Torsten Grust, "Accelerating XPath location steps", SIGMOD 2002,
  <https://doi.org/10.1145/564691.564705>: number the nodes of a document in
  the order they are met, so an axis is a range of numbers.
- Torsten Grust, Maurice van Keulen and Jens Teubner, "Staircase Join: Teach
  a Relational DBMS to Watch its (Axis) Steps", VLDB 2003,
  <https://www.vldb.org/conf/2003/papers/S16P03.pdf>: evaluating steps over
  such numbers without visiting a node twice.

The port takes the numbering. It keeps child lists and parent links in the
records, and it does not evaluate axes as range scans over the numbers.

### Where it is

- `crates/xdm/src/tree.rs`: `Document`, `NodeData`, `NodeRef`, `document_order`, `is_same`, `order_key`

### Measured

Parsing the benchmark's sources takes 0.760 times Saxon-HE 13.0's time (89
cases, commit `f54b50c`; [performance.md](../performance.md)). The array has
not been measured against another layout in this port: it was a choice made at
the start, not a repair.

<a id="one-owner"></a>
## The document is the unit of ownership

Rust has no garbage collector, and nodes point both at their children and at
their parents. Counting references to each node would cost something at every
step of every path, and the parent links would make cycles that are never
freed. So the count is on the document. A handle that outlives an evaluation
holds the whole document; inside an evaluation a node is a plain borrow, which
costs nothing to copy, and the compiler proves that it cannot outlive its
document.

The cost is that keeping one node keeps its whole document.

The other values follow from the language. XPath's values cannot be changed
once made, and cannot contain themselves, so maps, arrays and function items
are reference-counted with no need for a cycle collector.

### Prior art

Region-based memory management: Mads Tofte and Jean-Pierre Talpin,
"Region-Based Memory Management", Information and Computation 132(2), 1997,
<https://doi.org/10.1006/inco.1996.2613>. Rust's lifetimes check here what that
paper infers.

### Where it is

- `crates/xdm/src/tree.rs`: `Node`, `NodeRef`
- `crates/xdm/src/arena.rs`: `TreeArena`

### Measured

Not compared with counting each node. The consequence is checked instead: the
port's documents are not `Send`, so evaluations through the Swift and Kotlin
binding run one at a time (`crates/xpath-ffi/src/lib.rs` says so).

<a id="destination-passing"></a>
## Results are written into a builder

An instruction that makes part of the result is handed the place to write it,
instead of returning a tree for its caller to copy in. A template ten calls
deep writes straight into the final result.

### Prior art

Destination-passing style. Yasuhiko Minamide, "A functional representation of
data structures with a hole", POPL 1998,
<https://doi.org/10.1145/268946.268953>; Amir Shaikhha, Andrew Fitzgibbon,
Simon Peyton Jones and Dimitrios Vytiniotis, "Destination-passing style for
efficient memory management", FHPC 2017,
<https://doi.org/10.1145/3122948.3122949>.

### Where it is

- `crates/xdm/src/builder.rs`: `Builder`
- `crates/xpath-ir/src/xslt/exec.rs`: `run`, `instr`

### Measured

Not compared with returning trees. A related cost was: the builder once copied
the text so far at every append, and adjacent text is now joined in place (cl
plan-0600).
