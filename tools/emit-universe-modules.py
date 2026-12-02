#!/usr/bin/env python3
# tools/emit-universe-modules.py — crates/xpath-ir/tests/data/qt3-universe-modules.json,
# the SUPPLEMENT to the universe export (plan-0034 S1): for each universe
# case whose QT3 test-case declares library modules (<module uri file>),
# that table, and the module files' text. The version-3 export carries
# neither (the CL driver reads <module> from the catalog when a module is
# asked for, *MODULE-LOCATIONS*), so fn:load-xquery-module had nothing to
# load; this goes when the exporter writes `modules' on universe rows.
# Read from the QT3 corpus at the export's own digest:
#   python3 -I tools/emit-universe-modules.py ~/.cache/cl-xml-vocabularies/corpora/qt3tests-83993587711d \
#       crates/xpath-ir/tests/data/qt3-universe.json > crates/xpath-ir/tests/data/qt3-universe-modules.json
import json, os, posixpath, sys
import xml.etree.ElementTree as ET

corpus, universe = sys.argv[1], sys.argv[2]
NS = '{http://www.w3.org/2010/09/qt-fots-catalog}'
export = json.load(open(universe, encoding='utf-8'))
digest = os.path.basename(os.path.normpath(corpus))
if export.get('corpus') and export['corpus'] not in (digest, digest.split('-')[-1]):
    sys.exit('the corpus %s is not the export\'s (%s)' % (digest, export['corpus']))
names_by_set = {}
for c in export['cases']:
    names_by_set.setdefault(c['set'], set()).add(c['name'])
cases, files = {}, {}
for s in sorted(names_by_set):
    path = os.path.join(corpus, s + '.xml')
    if not os.path.exists(path):
        continue
    for tc in ET.parse(path).getroot().iter(NS + 'test-case'):
        name = tc.get('name')
        if name not in names_by_set[s]:
            continue
        table = []
        for m in tc.findall(NS + 'module'):
            f = posixpath.normpath(posixpath.join(posixpath.dirname(s), m.get('file')))
            table.append({'uri': m.get('uri'), 'file': f})
            if f not in files:
                files[f] = open(os.path.join(corpus, f), encoding='utf-8').read()
        if table:
            cases[name] = table
json.dump({'format': 'qt3-universe-modules', 'corpus': digest, 'cases': cases, 'files': files},
          sys.stdout, indent=1, sort_keys=True, ensure_ascii=False)
print()
