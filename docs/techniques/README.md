# The techniques the port rests on

Each page describes one technique: what it is, whose idea it was, where the
code does it, and the measurement that shows it is worth having. They explain
the code's reasons; the W3C specifications say what the answers must be, and
nothing here changes an answer.

| page | in one line |
|---|---|
| [document-tree.md](document-tree.md) | a document is one array in document order, and a node is an index into it |
| [plans.md](plans.md) | an expression is compiled once to a tree whose names and variables are resolved, then evaluated by a `match` |
| [grammar.md](grammar.md) | the XQuery reader interprets the specification's own grammar, and a second reader checks it |
| [template-rules.md](template-rules.md) | template rules are filed by what they can match, and patterns are matched from the node upwards |
| [joins.md](joins.md) | a comparison inside a path is run as a hash join or a sorted join when that cannot change the answer |
| [deep-input.md](deep-input.md) | a source nested a million deep and a recursion with no end are both survived |
| [regular-expressions.md](regular-expressions.md) | XPath's regular expressions are translated, and matched by an automaton where they can be |

## How to read a page

Every section has a stable id, written above its heading, so a comment or an
issue can name it: `docs/techniques/joins.md#hash-join`. An id is never
reused or renamed; a section that is replaced keeps its id and says what
replaced it. The code cites a section as it cites a specification, by a key,
the id and the heading: `spec:doc-rust-joins#hash-join` names this page's
section in any of the three sibling repositories, and
[the citations check](../testing.md#the-citations) holds both ends together.

- **Prior art** names the source by author, year and a permanent address.
  Listing it means the technique is of that kind, not that the authors'
  design was copied.
- **Where it is** names files and the identifiers in them. A test
  (`crates/xml/tests/docs.rs`) fails when one no longer exists.
- **Measured** gives the number, the commit or the record that measured it,
  and what was compared. `cl plan-0645` is a process record kept with the
  Common Lisp engine and not published. Times are from one Apple silicon Mac
  unless the page says otherwise. XT-Speedo is Saxonica's benchmark, and
  xsltmark and XMark are families of cases within it.

## Where Saxon's technique was an input

The README describes the clean room. A written description of which general
techniques Saxon-HE 13 uses, made by a separate reader and reviewed before any
implementer saw it, was an input to three pieces of work (cl plan-0645): the
template rule index ([template-rules.md](template-rules.md#rule-index)),
positional access ([template-rules.md](template-rules.md#sibling-positions),
[plans.md](plans.md#one-evaluation)) and the joins
([joins.md](joins.md)). No other page had such an input.

## What is not here

The port does not have everything the Common Lisp engine has. In particular:

- **No streaming automaton.** A streamable stylesheet runs over a tree. The
  engine has one ([its page][streaming]). The browser prototype in `js/`
  cuts a document into records and transforms them in batches, which is right
  only for a stylesheet that treats each record alone.
- **No index for a value in a pattern**, such as `match="row[id='0432']"`: the
  predicate is evaluated at each row. The engine builds one
  ([its page][value-index]).
- **No perfect hash for names.** Names are compared as strings. The engine
  measured a perfect hash generated from a schema and did not adopt it
  ([its page][perfect-hash]).

[streaming]: https://github.com/afluentlife-loom/cl-xml-vocabularies/blob/main/docs/techniques/streaming.md
[value-index]: https://github.com/afluentlife-loom/cl-xml-vocabularies/blob/main/docs/techniques/template-rules.md#value-index
[perfect-hash]: https://github.com/afluentlife-loom/cl-xml-vocabularies/blob/main/docs/techniques/validation.md#perfect-hash
