#!/usr/bin/env python3
# tools/emit-grapheme-tables.py — crates/xdm/src/grapheme_data.rs from the
# CL engine's UAX #29 tables (cl-xml-vocabularies src/fn/fn40-unicode-tables.lisp:
# +GRAPHEME-CLUSTER-BREAK-RANGES+, +EXTENDED-PICTOGRAPHIC-RANGES+ and
# +INDIC-CONJUNCT-BREAK-RANGES+, each a flat vector of START END [CLASS]),
# so the port's fn:graphemes splits by the same Unicode 15.1.0 properties
# as the engine's FN:|graphemes| (cl plan-0346 G1, decision 564).
#   python3 -I tools/emit-grapheme-tables.py CL/src/fn/fn40-unicode-tables.lisp > crates/xdm/src/grapheme_data.rs
import re, sys, hashlib
path = sys.argv[1]
text = open(path, encoding='utf-8').read()
sha = hashlib.sha256(text.encode('utf-8')).hexdigest()

def vector(name):
    start = text.index('(defparameter %s' % name)
    body = text[text.index('#(', start) + 2:]
    return body[:body.index(')')].split()

def classed(name):
    v = vector(name)
    return [(int(v[i][2:], 16), int(v[i + 1][2:], 16), v[i + 2][1:]) for i in range(0, len(v), 3)]

def plain(name):
    v = vector(name)
    return [(int(v[i][2:], 16), int(v[i + 1][2:], 16)) for i in range(0, len(v), 2)]

def camel(kw):
    return ''.join(p.capitalize() for p in kw.split('-'))

gcb = classed('+grapheme-cluster-break-ranges+')
pict = plain('+extended-pictographic-ranges+')
incb = classed('+indic-conjunct-break-ranges+')
gcb_classes = sorted({c for _, _, c in gcb})
incb_classes = sorted({c for _, _, c in incb})

print('//! UAX #29 extended grapheme cluster properties (Unicode 15.1.0), emitted by')
print('//! tools/emit-grapheme-tables.py from the CL engine\'s src/fn/fn40-unicode-tables.lisp')
print('//! (sha256 %s):' % sha)
print('//! its three range tables, sorted and disjoint, for fn:graphemes. Regenerate, never edit.')
print()
print('/// Grapheme_Cluster_Break; a code point in no range is Other.')
print('#[derive(Clone, Copy, Debug, PartialEq, Eq)]')
print('pub enum Gcb {')
for c in gcb_classes:
    print('    %s,' % camel(c))
print('    Other,')
print('}')
print()
print('/// Indic_Conjunct_Break; a code point in no range is None.')
print('#[derive(Clone, Copy, Debug, PartialEq, Eq)]')
print('pub enum Incb {')
for c in incb_classes:
    print('    %s,' % camel(c))
print('}')
print()
print('/// Grapheme_Cluster_Break ranges: (start, end, class), %d rows.' % len(gcb))
print('pub const GRAPHEME_CLUSTER_BREAK: &[(u32, u32, Gcb)] = &[')
for a, b, c in gcb:
    print('    (0x%X, 0x%X, Gcb::%s),' % (a, b, camel(c)))
print('];')
print()
print('/// Extended_Pictographic ranges: (start, end), %d rows.' % len(pict))
print('pub const EXTENDED_PICTOGRAPHIC: &[(u32, u32)] = &[')
for a, b in pict:
    print('    (0x%X, 0x%X),' % (a, b))
print('];')
print()
print('/// Indic_Conjunct_Break ranges: (start, end, class), %d rows.' % len(incb))
print('pub const INDIC_CONJUNCT_BREAK: &[(u32, u32, Incb)] = &[')
for a, b, c in incb:
    print('    (0x%X, 0x%X, Incb::%s),' % (a, b, camel(c)))
print('];')
