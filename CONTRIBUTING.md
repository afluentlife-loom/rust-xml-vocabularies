# Contributing to weft (rust-xml-vocabularies)

**Issues and pull requests: to be decided.** Whether this repository takes
issues and pull requests from outside, and on what terms, has not been
decided yet. Until it is, please do not open pull requests.

What is settled:

- The licence is MIT (`LICENSE`); a contribution would be under it.
- **The clean room.** Code here is written from the W3C specifications, the
  published literature ([`docs/techniques/`](docs/techniques/README.md)), the
  Common Lisp engine's own sources and measurements, and never from Saxon's
  source. Running Saxon and comparing its output with the port's is allowed.
  So a change must not be written with Saxon's source open, or from memory of
  it: if you have read the part of Saxon that does what you would change,
  leave that part to someone else.
- A change comes with a test that fails without it, and lowers no floor
  ([`docs/testing.md`](docs/testing.md)).
- No crate is added to the library crates without a decision first.
