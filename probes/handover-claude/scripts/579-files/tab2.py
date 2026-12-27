import re
import json,collections
R=collections.defaultdict(dict)
for l in open(__import__('sys').argv[1]):
    j=json.loads(l); R[(j['prog'],j['mode'])][j['bin']]=j
def c(j):
    if 'stop' not in j: return 'ERR '+j.get('err','')[:90]
    return f"{'PUB' if j['published'] else 'none':4} {j['stop']}/{j['state']} pins {j['pins']} jr {j['jr']} rounds {j['rounds']} run {j['pre']}->{j['post']} verify {j['verify']}"
for k in sorted(R,key=lambda k:(k[1],k[0])):
    v=R[k]; print('##',*k)
    for b in('main','571','571r','fin'):
        if b in v: print('  %-5s'%b,c(v[b]), 'causes',[x[0]+('@'+(re.findall(r'/([^/"]+)"',x[2]) or ['?'])[0] if x[2][:1]=='{' else '') for r in v[b].get('blame',[]) for x in r])
    ds={b:'\n'.join(v[b].get('diff',[])) for b in v}
    if len(set(ds.values()))>1:
        for b in ds: print('    diff',b,'|',ds[b].replace('\n','\n         '))
print('WRONG:',[(k,b,j['pre'],j['post'],j['verify']) for k,v in R.items() for b,j in v.items() if j.get('published') and (j['pre']!=j['post'] or j['verify']!='verified')])
