#!/usr/bin/env python3
# plan-0030 S3: tests/data/xquery-parity-sample.json from the CL export's
# qt3-xquery-cases.json (plan-0027 S3, version 4, 21 MB, not committed):
#   python3 -I tools/xquery-parity-sample.py qt3-xquery-cases.json crates/xpath-ir/tests/data/xquery-parity-sample.json
import json, sys
src, out = sys.argv[1], sys.argv[2]
x = json.load(open(src, encoding='utf-8'))
def heads(j, acc):
    if isinstance(j, dict):
        if 'h' in j: acc.add(j['h'])
        # cl plan-0649: CL's mark on an enclosed expression's element
        # constructor, the one-member sequence around an element, adds no
        # head, so it is a feature of its own
        a = j.get('a')
        if j.get('h') == 'sequence' and isinstance(a, list) and len(a) == 1 and isinstance(a[0], dict) and a[0].get('h') == 'element':
            acc.add('mark:enclosed-element')
        for v in j.values(): heads(v, acc)
    elif isinstance(j, list):
        for v in j: heads(v, acc)
covered, pick = set(), []
keys = set()
for c in x['cases']:
    hs = set(); heads(c.get('ir'), hs); heads(c.get('prolog'), hs)
    feats = {k for k in ('settings','prolog','externals','namespaces','modules') if c.get(k)}
    sig = hs | {'member:'+f for f in feats}
    if c.get('ir') and c['ir'].get('h') == 'static-error': sig |= {'err:'+c['ir']['a'][0]}
    if sig - covered:
        covered |= sig; pick.append(c)
envs = {c['env'] for c in pick if c.get('env')}
docs = {m['file'] for c in pick for m in c.get('modules') or [] if m.get('file')}
o = {k: x[k] for k in ('format','version','subset','corpus','virtual-root','grammars')}
o['note'] = 'plan-0030 fixture: rows of qt3-xquery-cases.json (plan-0027 S3, version 4) chosen so every IR head, module member and static-error code in the file appears once, and CL\'s enclosed-element mark (cl plan-0649); only the module documents they import'
o['documents'] = {d: x['documents'][d] for d in sorted(docs)}
o['environments'] = {e: x['environments'][e] for e in sorted(envs)}
o['cases'] = pick
json.dump(o, open(out, 'w', encoding='utf-8'), ensure_ascii=False, separators=(',', ':'))
print(len(pick), len(envs), len(docs))
