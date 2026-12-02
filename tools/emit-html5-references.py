#!/usr/bin/env python3
# tools/emit-html5-references.py — crates/xdm/src/html5_references.rs from
# the CL engine's table of HTML's named character references
# (cl-xml-vocabularies src/dom/html5-character-references.lisp,
# +HTML5-CHARACTER-REFERENCES+: (NAME CODE...) rows, WHATWG's entities.json),
# so the port's fn:char reads the same 2,125 names as the engine's FN:|char|
# (cl plan-0346 G4, decision 564). The source's WHATWG notice is carried
# into the output, as its BSD 3-Clause licence asks.
#   python3 -I tools/emit-html5-references.py CL/src/dom/html5-character-references.lisp > crates/xdm/src/html5_references.rs
import re, sys, hashlib
path = sys.argv[1]
text = open(path, encoding='utf-8').read()
sha = hashlib.sha256(text.encode('utf-8')).hexdigest()
start = text.index('(defparameter +html5-character-references+')
body = text[start:text.index('(defparameter', start + 1)]
rows = [(m.group(1), [int(c) for c in m.group(2).split()]) for m in re.finditer(r'\("([^"]+)"((?: \d+)+)\)', body)]
rows.sort(key=lambda r: r[0].encode('utf-8'))
notice = []
for line in text.splitlines():
    if line.startswith(';;;; From the HTML Standard'):
        notice.append(line)
    elif notice and line.startswith(';;;;'):
        notice.append(line)
    elif notice:
        break
print('//! HTML\'s named character references, emitted by tools/emit-html5-references.py')
print('//! from the CL engine\'s src/dom/html5-character-references.lisp')
print('//! (sha256 %s):' % sha)
print('//! %d names, sorted by their bytes for a binary search. Regenerate, never edit.' % len(rows))
print('//!')
for line in notice:
    print('//!' + line[4:].rstrip())
print()
print('/// (name, its code points) — a name may stand for two.')
print('pub const HTML5_REFERENCES: &[(&str, &[u32])] = &[')
for name, codes in rows:
    print('    ("%s", &[%s]),' % (name, ', '.join('0x%X' % c for c in codes)))
print('];')
