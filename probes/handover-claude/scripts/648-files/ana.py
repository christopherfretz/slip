import json,collections,re,sys
rows=[json.loads(l) for l in open(sys.argv[1])]
only=sys.argv[2] if len(sys.argv)>2 else ''
def first(e):
    ls=[l for l in e.splitlines() if re.search(r'error|undefined|unrecognized|multiple def|ld:',l)]
    return re.sub(r'(/[^\s:]+/)+','',(ls or e.splitlines() or ['?'])[0])[:170]
n=collections.defaultdict(lambda: collections.defaultdict(set)); D=collections.defaultdict(list)
for r in rows:
    if only not in r['bin']: continue
    k=(r['bin'].rsplit('-',1)[0],r['kind']+':'+str(r.get('mode','')),r['loc']); n[k]['tests'].add(r['test'])
    n[k]['n'].add(id(r))
    for g in('13','14'):
        q=r.get(g)
        if not q: continue
        if 'shim' in q: n[k]['shimerr '+q['shim'][:80]].add(id(r))
        elif q['differs']:
            n[k]['d'+g].add(id(r)); what=('CC clang rc %s | '%r['clang']['rc']+(first(q['err']) if r['clang']['rc']==0 else 'accepted; clang: '+first(r['clang'].get('err','')))) if r['kind']=='cc' else 'RUN clang %s g %s'%tuple(json.dumps([x['rc'],x.get('out','')[:40]]) for x in(r['clang'],q))
            D[k[0],r['test'],r['loc'],r['kind'],what].append((g,q.get('keep')))
sys.path.insert(0,"$BUILD/648-scratch"); from fnat import fn
for k,v in sorted(n.items()): print(k[0],k[1],k[2],fn(k[2]),'tests',len(v['tests']),'n',len(v['n']),{a:len(b) for a,b in v.items() if a not in('tests','n')})
print()
for k,v in sorted(D.items()): print(*k,'|',collections.Counter(g for g,_ in v).most_common(),v[0][1])
