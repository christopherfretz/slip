"""Compare the first fold before a round cap can suppress pin adoption.

Each argument is a directory containing pins-explain.1, plus an optional
summary.json and placement-hazards.1.jsonl. Subdirectories are searched.
"""
from collections import Counter, defaultdict
from pathlib import Path
import json
import sys
import mmap

def find(root, name):
    hits = list(root.rglob(name))
    if len(hits) > 1:
        raise ValueError((name, hits))
    return hits[0] if hits else None

def norm(path):
    return path.split('/llvm/',1)[-1]

def summary_fields(path):
    # The pretty-printed target summary can exceed 2 GiB. Skip receipt
    # inventories. Only the first round is comparable to the capped arm.
    with path.open('rb') as src, mmap.mmap(src.fileno(), 0, access=mmap.ACCESS_READ) as db:
        def value(marker, start=0, reverse=False):
            pos = (db.rfind if reverse else db.find)(marker, start)
            if pos < 0:
                raise ValueError(marker)
            pos += len(marker)
            buf = db[pos:pos + 2**20].decode('utf-8', errors='ignore')
            return json.JSONDecoder().raw_decode(buf.lstrip())[0]

        if db[:2] != b'{\n':
            run = json.loads(db[:])
            return run['plan'], run['tool_kiln'], run['rounds'][0], run.get('assumptions', {})
        plan = value(b'\n  "plan": ')
        tool = value(b'\n  "tool_kiln": ', reverse=True)
        first = value(b'\n  "rounds": [', reverse=True)
        assumptions = {}
        if b'\n  "assumptions": {' in db[:1024]:
            assumptions['a5'] = value(b'\n    "a5": ')
            a7 = db.find(b'\n    "a7": {')
            if a7 >= 0:
                assumptions['a7'] = {
                    k: value(('\n      "' + k + '": ').encode(), a7)
                    for k in ('requested', 'enabled', 'discovered', 'allowed', 'refused')
                }
        return plan, tool, first, assumptions

def read(root):
    ledger = find(root, 'pins-explain.1')
    pins = {}
    classes = {}
    sites = Counter()
    for line in ledger.read_text().splitlines():
        row = line.split('\t')
        if row[0] == 'pin':
            _, key, ns, groups = row
            assert key not in pins
            pins[key] = (tuple(sorted(groups.removeprefix('classes=').split(','))), int(ns.split('=')[1]))
        if row[0] == 'class':
            classes[row[1]] = {k:int(v) for k,v in (kv.split('=') for kv in row[2:])}
        if row[0] == 'site':
            _,cause,reason,file,lo,hi,name,count,obs,macro,none,spell = row
            sites[(norm(file),lo,hi,cause,reason,name,count,obs,macro,none,spell)] += 1
    for cls, entry in classes.items():
        assert entry['pins'] == sum(cls in cs for cs,_ in pins.values()), cls
        assert entry['only'] == sum((cls,) == cs for cs,_ in pins.values()), cls
    print('ledger',root.name,len(pins),'pins',sites.total(),'sites')
    summary = find(root,'summary.json')
    if summary:
        plan, tool, r, assumptions = summary_fields(summary)
        print('plan', plan, 'Kiln', tool)
        print('round', {k:r.get(k) for k in ['stop_reason','pins_added','movers','planned','stay_not_honoured','contested','placement_assumptions']})
        for key, val in assumptions.items():
            if isinstance(val,dict):
                print(key, {k:len(v) if isinstance(v,(list,dict)) else v for k,v in val.items()})
        for refusal in assumptions.get('a5', {}).get('refused', []):
            print('A5 refusal', refusal['name'], refusal['reason'])
    census = find(root,'placement-hazards.1.jsonl')
    cuts = Counter()
    observers = {}
    heads = defaultdict(Counter)
    if census:
        with census.open() as src:
            for line in src:
                row = json.loads(line)
                query = row['query']
                main = norm(row['main'])
                assert observers.setdefault(row['observer'], main) == main
                first = next((h for h in row['hazards'] if not h['waived']),None)
                op = (first or {}).get('chain_opener') or {}
                kind = (norm(op.get('file','')), op.get('line'), (first or {}).get('rule'))
                heads[kind][query, row['diagnostic_agrees']] += 1
                cuts[row['observer'],main,query,norm(row['file']),row['offset'],row['refusal'],row['kiln_verdict'],row['diagnostic_verdict'],kind] += 1
        print('census',cuts.total(),'cuts',len(cuts),'distinct',len(observers),'observer IDs')
        for k,v in sorted(heads.items(),key=lambda kv:-kv[1].total())[:7]:
            print('  ',k,v.total(),dict(v))
    return pins, classes, sites, cuts, (plan, tool) if summary else None

def diff(a,b):
    pa,ca,sa,qa,ma=a
    pb,cb,sb,qb,mb=b
    if ma and mb:
        print("same plan", ma[0] == mb[0], "same Kiln", ma[1] == mb[1])
    shared = pa.keys() & pb.keys()
    print('equal complete ledger tables', pa == pb and ca == cb and sa == sb)
    print('common',len(shared),'removed',len(pa)-len(shared),'added',len(pb)-len(shared))
    print('common class changes',sum(pa[k][0]!=pb[k][0] for k in shared),'witness count changes',sum(pa[k][1]!=pb[k][1] for k in shared))
    print('class old new removed added shared')
    for cls in sorted(ca.keys()|cb.keys()):
        old = {k for k,(cs,_) in pa.items() if cls in cs}
        new = {k for k,(cs,_) in pb.items() if cls in cs}
        print(cls,len(old),len(new),len(old-new),len(new-old),len(new&old))
    for label, delta, keys, source in [('removed',sa-sb,pa.keys()-pb.keys(),pa),('added',sb-sa,pb.keys()-pa.keys(),pb)]:
        print(label,'key classes',Counter(source[k][0] for k in keys).most_common(15))
        by_file = Counter()
        for row,n in delta.items():
            by_file[row[0], row[3] if row[3]!='site_refused' else row[4],row[-1]] += n
        print(label,'site rows',delta.total(),by_file.most_common(12))
    if qa and qb:
        old = {row[0] for row in qa}
        new = {row[0] for row in qb}
        print('observers with cuts',len(old & new),'common,',len(old-new),'removed,',len(new-old),'added')
        for label, delta in [('removed', qa-qb), ('added', qb-qa)]:
            classes = Counter()
            for key, count in delta.items():
                classes[key[2], key[-1]] += count
            print(label,'first hazards',classes.most_common(8))
        print('census first-hazard joined by reader, query, range, verdicts and opener', (qa&qb).total(), 'removed',(qa-qb).total(),'added',(qb-qa).total())

if __name__ == '__main__':
    a,b=map(lambda s: read(Path(s)),sys.argv[1:3])
    diff(a,b)
