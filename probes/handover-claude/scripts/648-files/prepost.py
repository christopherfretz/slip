"""prepost.py <tag> [bin]: per fixture, per lane: g++ rejects a POST image whose PRE image g++ accepts (clang accepting both)."""
import json,re,sys,collections
F=collections.defaultdict(lambda: collections.defaultdict(list))
ROLE={'zz_pre':'pre','zz_epre':'pre','zz_post':'post','zz_engine':'post'}
for l in open(f'log/{sys.argv[1]}.jsonl'):
    r=json.loads(l)
    if r['kind']!='cc' or (len(sys.argv)>2 and sys.argv[2] not in r['bin']): continue
    s=' '.join([*r['args'],r['cwd']]); m=re.search(r'/([^/ ]+)/(zz_e?pre|zz_post|zz_engine)/([^ ]*\.(?:cpp|cc|h))?',s)
    if not m: continue
    for g in('13','14','13O2','14O2'):
        q=r.get(g)
        if q and 'rc' in q: F[r['bin'].rsplit('-',1)[0],re.sub(r'-\d+-\d+$','',m[1]),g][ROLE[m[2]]].append((m[3],r['clang']['rc'],q['rc'],q.get('err','')[:0] or next((x for x in q.get('err','').splitlines() if 'error' in x),'')[-150:],q.get('keep'),r['test']))
n=0
for k,v in sorted(F.items()):
    bad=lambda x:[y for y in v[x] if y[1]==0 and y[2]!=0]
    P,Q={y[0] for y in bad('pre')},bad('post')
    seen={y[0] for y in v['pre']}
    new=[y for y in Q if y[0] not in P]
    if new and k[2] in('13','13O2'): n+=1; print(k,new[0][5],new[0][0],'pre seen' if new[0][0] in seen else 'PRE NOT SEEN',new[0][3],new[0][4])
print('fixtures',len({k[:2] for k in F}),'new-in-post',n)
