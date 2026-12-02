#!/usr/bin/env python3
# tools/emit-expath-binary.py — crates/xpath-ir/src/expath_binary_40.rs from
# the CL engine's EXPath Binary module (cl-xml-vocabularies
# src/expath/binary.lisp): +BINARY-40-SIGNATURES+, every signature of EXPath
# Binary 4.0 (the QT4 CG editor's draft of 22 October 2026) one row per
# arity, and +BINARY-40-ERROR-CODES+, its Appendix B's eight codes — so the
# port's bin: functions are admitted and converted by the engine's own rows
# (cl plan-0353 G2). A type is written as xdm-generated writes F&O 4.0's
# (function_signatures_40.rs): xs:T an Atomic, (A | B) a Choice, enum(…) an
# Enum; bin:infer-encoding's record(encoding as xs:string, offset as
# xs:integer), a result type no call door reads, as map(*).
#   python3 -I tools/emit-expath-binary.py CL/src/expath/binary.lisp > crates/xpath-ir/src/expath_binary_40.rs
import re, sys, hashlib
path = sys.argv[1]
text = open(path, encoding='utf-8').read()
sha = hashlib.sha256(text.encode('utf-8')).hexdigest()

def block(name):
    start = text.index('(defparameter ' + name)
    return text[start:text.index('\n  "', start)]

rows = re.findall(r'\("([a-z0-9-]+)" \(((?:"[^"]*" ?)*)\) "([^"]*)"\)', block('+binary-40-signatures+'))
codes = re.findall(r'"([a-z-]+)"', block('+binary-40-error-codes+'))

def occurrence(t):
    for suffix, occ in (('?', 'Optional'), ('*', 'ZeroOrMore'), ('+', 'OneOrMore')):
        if t.endswith(suffix):
            return t[:-1], occ
    return t, 'One'

def item(t):
    if t.startswith('xs:'):
        return 'ItemType::Atomic("%s")' % t[3:]
    if t.startswith('(') and t.endswith(')'):
        return 'ItemType::Choice(&[%s])' % ', '.join(item(a.strip()) for a in t[1:-1].split('|'))
    if t.startswith('enum('):
        return 'ItemType::Enum(&[%s])' % ', '.join('"%s"' % v for v in re.findall(r"'([^']*)'", t))
    if t.startswith('record('):
        return 'ItemType::MapWildcard'
    raise SystemExit('a type this emitter does not write: ' + t)

def seq(t):
    t, occ = occurrence(t.strip())
    return 'SequenceType { item: %s, occurrence: Occurrence::%s }' % (item(t), occ)

print('//! EXPath Binary 4.0\'s signatures and error codes, emitted by')
print('//! tools/emit-expath-binary.py from the CL engine\'s src/expath/binary.lisp')
print('//! (sha256 %s): +BINARY-40-SIGNATURES+, %d rows, one per' % (sha, len(rows)))
print('//! arity, and +BINARY-40-ERROR-CODES+. Regenerate, never edit.')
print()
print('use xdm_generated::function_table::{FunctionSignature, ItemType, Occurrence, SequenceType};')
print()
print('/// The module\'s namespace, of its functions and of its error codes.')
print('pub const BINARY_NS: &str = "http://expath.org/ns/binary";')
print()
print('/// (local name, signature), in the engine\'s order.')
print('pub const SIGNATURES: &[(&str, FunctionSignature)] = &[')
for local, params, result in rows:
    ps = re.findall(r'"([^"]*)"', params)
    print('    ("%s", FunctionSignature { params: &[%s], result: %s }),' % (local, ', '.join(seq(p) for p in ps), seq(result)))
print('];')
print()
print('/// EXPath Binary 4.0, Appendix B: the codes a bin: function raises.')
print('pub const ERROR_CODES: &[&str] = &[%s];' % ', '.join('"%s"' % c for c in codes))
