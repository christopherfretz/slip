#!/usr/bin/env python3
# writes for-622.md: every C-linkage program of WP-625 with its values, main 48cf25e600 against the head of WP-625
import os,re,sys
sys.dont_write_bytecode=True; H=os.path.dirname(os.path.abspath(__file__)); sys.path.insert(0,H)
from cases import CASES
O='$BUILD/625-scratch/'
def rd(p,b):
    out={}
    for s in ('20','23'):
        try: L=open(f'{O}{p}-{b}-{s}.log')
        except FileNotFoundError: continue
        for l in L:
            m=re.match(r'^(\S+) c\+\+(\d+) (\w+): exit (\d+) stop (\S+) verdict (.*?) before (.*?) after (.*?) pins (\[.*?\]) frozen (.*?)(  <<<.*)?$',l.rstrip())
            if m: out[m[1],m[2],m[3]]=m.groups()
    return out
def cell(g):
    if g is None: return 'not run'
    code,stop,v,bef,aft,pins=g[3],g[4],g[5],g[6],g[7],g[8]
    a=re.sub(r'NOBUILD.*','does not link',aft)
    if code!='0': return f'stops, nothing published (before {bef})'
    if aft=='-': return f'nothing published (before {bef}), pins {pins}'
    return f'`{v}` {bef} -> {a}, pins {pins}'
fam=['ck','cs','ch','ci','cb','cl','cu','pm','tx']
want=lambda n:not n.startswith(('cu-adl','pm-','tx-')) or n.startswith(('pm-c-','tx-c-def','tx-var-c'))
rows=[];missing=0;wrong=[]
for p in fam:
    m,g=rd(p,'main'),rd(p,'g5'); 
    if p=='tx' and not m: m=rd('txx','main') 
    for n in [k for k in CASES if k.startswith(p+'-') and want(k)]:
        for mode in ('ordinary','ladders'):
            c=[cell(d.get((n,s,mode))) for d in (m,g) for s in ('20','23')]
            missing+=c.count('not run')
            one=lambda a,b:a if a==b else f'C++20: {a}; C++23: {b}'
            a,b=one(*c[:2]),one(*c[2:])
            rows.append(f'| `{n}` | {mode} | {a} | {"the same" if a==b else b} |')
            x=m.get((n,'20',mode))
            if x and x[7]!='-' and x[7]!=x[6]: wrong.append(f'`{n}` {mode}')
t=open(H+'/for-622-head.md').read().replace('@MISSING@',str(missing)).replace('@WRONG@',', '.join(wrong))
out=t+'\n| program | mode | main | head |\n|---|---|---|---|\n'+'\n'.join(rows)+'\n\n## Programs\n'
for p in fam:
    for n in [k for k in CASES if k.startswith(p+'-') and want(k)]:
        out+=f'\n### {n}\n'
        for f,x in CASES[n]['files'].items(): out+=f'\n`{f}`\n```cpp\n{x.rstrip()}\n```\n'
open(H+'/for-622.md','w').write(out); print(len(rows),'rows, not run',missing,'wrong on main',len(wrong))
