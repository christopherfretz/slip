import json
L='/build/slip-helper/zz-206c/logs/'
for s in ('test','kiln'):
    h=json.load(open(L+f'head_{s}.lists.json')); m=json.load(open(L+f'main_{s}.lists.json'))
    print(f'== {s}: head {len(h)} binaries, main {len(m)}')
    print('  only main:', sorted(set(m)-set(h))); print('  only head:', sorted(set(h)-set(m)))
    for k in sorted(set(h)&set(m)):
        a,b=m[k],h[k]
        if a['tests']!=b['tests'] or a['ignored']!=b['ignored'] or a['rc']!=b['rc']:
            gone=sorted(set(a['tests'])-set(b['tests'])); new=sorted(set(b['tests'])-set(a['tests']))
            print(f'  {k}: tests {len(a["tests"])}->{len(b["tests"])} ignored {len(a["ignored"])}->{len(b["ignored"])} rc {a["rc"]}->{b["rc"]}; dropped {gone[:6]}{"..." if len(gone)>6 else ""}; added {len(new)} e.g. {new[:4]}')
    print('  totals main', sum(len(v['tests']) for v in m.values()), 'head', sum(len(v['tests']) for v in h.values()))
