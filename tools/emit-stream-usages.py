#!/usr/bin/env python3
# tools/emit-stream-usages.py — crates/xpath-ir/src/xslt/stream_usages.rs from
# the CL engine's src/eval/stream-usages-derived.lisp, itself read out of the
# markup of XSLT 3.0 §19.8.9 Classifying Calls to Built-In Functions: one row
# per built-in function and arity — the usage of each operand, or the call it
# is equivalent to, or the section holding its own rules (cl plan-0699).
#   python3 -I tools/emit-stream-usages.py CL/src/eval/stream-usages-derived.lisp > crates/xpath-ir/src/xslt/stream_usages.rs
import re, sys, hashlib
text = open(sys.argv[1], encoding='utf-8').read()
sha = hashlib.sha256(text.encode('utf-8')).hexdigest()
row = re.compile(r'^\s+\(:(proforma|equivalent|special) "([^"]+)" "([^"]+)" (\d+|nil) (\(\)|\([^)]*\)|nil|"[^"]*") "', re.M | re.I)
rows = []
for kind, prefix, local, arity, detail in row.findall(text):
    n = None if arity.lower() == 'nil' else int(arity)
    if kind == 'proforma':
        us = ', '.join(u[1:].capitalize() for u in detail.strip('()').split()) if detail.lower() != 'nil' else ''
        rows.append(f'    ("{prefix}", "{local}", Row::Proforma({n}, &[{us}])),')
    elif kind == 'equivalent':
        ts = ', '.join(re.findall(r'"[^"]*"', detail))
        rows.append(f'    ("{prefix}", "{local}", Row::Equivalent({n}, &[{ts}])),')
    else:
        rows.append(f'    ("{prefix}", "{local}", Row::Special({detail})),')
declared = len(re.findall(r'^\s+\(:(?:proforma|equivalent|special) "', text, re.M))
assert declared == len(rows), (declared, len(rows))
print('//! The operand usages of the built-in functions (XSLT 3.0 §19.8.9 Classifying')
print('//! Calls to Built-In Functions), emitted by tools/emit-stream-usages.py from the')
print("//! CL engine's src/eval/stream-usages-derived.lisp")
print(f'//! (sha256 {sha}).')
print('//! Regenerate, never edit.')
print()
print('use super::streamability::Usage::{self, Absorption, Inspection, Navigation, Transmission};')
print()
print('#[derive(Clone, Copy, Debug, PartialEq)]')
print('pub enum Row {')
print('    /// Its arity, and the usage of each operand.')
print('    Proforma(usize, &\'static [Usage]),')
print('    /// Its arity, and the arguments of the call it is equivalent to: "x" the')
print('    /// next argument supplied, "." the context item, "/" the root.')
print('    Equivalent(usize, &\'static [&\'static str]),')
print('    /// The section of XSLT 3.0 that holds its rules.')
print('    Special(&\'static str),')
print('}')
print()
print(f'/// {len(rows)} rows: (prefix, local name, row), in the specification\'s order.')
print('pub const STREAM_USAGES: &[(&str, &str, Row)] = &[')
print('\n'.join(rows))
print('];')
