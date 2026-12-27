# k5604.py <db label>: the prototype's two bits against the second parse (the census answers), unit by unit
import importlib.util,json,os,re,subprocess,sys
from concurrent.futures import ThreadPoolExecutor
src=open('$BUILD/651-scratch/cmpn.py').read(); exec('import os\n'+src[src.index('class R'):src.index('A,B=')])
K='$BUILD/target/kiln5604/release/kiln++'
def entry_of(l):
    d=f'final.{l}'; E=json.load(open(l+'.json')); p=f'{d}/store/plans/'; b=open(p+os.listdir(p)[0],'rb').read()
    pos=sorted((b.find(bytes.fromhex(u)),u) for u in os.listdir(d+'/units')); assert pos[0][0]>=0
    out={}
    for (i,u),nx in zip(pos,pos[1:]+[(len(b),'')]):
        c=b[i+32:nx[0]]
        m=[e for e in E if e['directory'].encode() in c and bytes([len(e['arguments'][-1])&127|(128 if len(e['arguments'][-1])>127 else 0)]) and e['file'].encode() in c or (e['directory']+'+').encode()[:-1] in c and e['arguments'][-1].encode() in c and b'/'.join([e['directory'].encode(),e['arguments'][-1].encode()])==e['file'].encode()]
        m=[e for e in m if l!='folder' or re.search(re.escape(e['directory'].encode())+rb'[^/a-zA-Z0-9_.]',c)]
        assert len(m)==1,(u,len(m),[e['file'] for e in m][:4]); out[u]=m[0]
    assert len({e['file'] for e in out.values()})==len(out); return out
def run(e,lvl,env={},pre=[]):
    a=[];x=e['arguments'][1:];i=0
    while i<len(x):
        if x[i] in('-o','-MF','-MT','-MQ'): i+=2; continue
        if x[i] in('-c','-MD','-MMD') or x[i].startswith('-Werror'): i+=1; continue
        a.append(x[i]); i+=1
    r=subprocess.run(['nice','-n','10',*pre,K,'-fsyntax-only','-w','-fkiln-dump-startup-summary',f'-fclang-compat={lvl}',*a],cwd=e['directory'],capture_output=True,text=True,errors='replace',env={**os.environ,**env})
    m=re.search(r'startup-summary (.*)',r.stdout); return r,dict((k,int(v)) for k,v in (t.split('=') for t in m[1].split())) if m and '=' in m[1] else None
if __name__=='__main__':
    for l in sys.argv[1:]:
        lvl=22 if l.endswith('.22') else 19; U=entry_of(l); d=f'final.{l}'
        def one(u):
            t,_=rd(d,u,1); r,k=run(U[u],lvl); return u,t,r,k
        with ThreadPoolExecutor(4) as p: Q=list(p.map(one,U))
        c={}; und=0; undi=0; op=0; none=[]; dis=[]; acts=0
        for u,t,r,k in Q:
            if not isinstance(t,list) or k is None: none.append((U[u]['file'],type(t).__name__,r.returncode,r.stderr[-200:])); continue
            a=any(i for _,i,_,_ in t); b=len(t)>=2; ka,kb=bool(k['instantiated_startup']),bool(k['two_startup_actions'])
            c[(a,b,ka,kb)]=c.get((a,b,ka,kb),0)+1; und+=k['undecided']; undi+=k['undecided_instantiated']; op+=k['opaque']
            acts+=len(t)!=k['actions']+k['undecided']
            if (a,b)!=(ka,kb): dis.append((U[u]['file'],(a,b),(ka,kb),[(n,i,h) for n,i,h,_ in t][:4],k))
        print(f'== {l} level {lvl}: units {len(Q)}, no answer {len(none)} {none[:2]}; (second parse a,b; prototype a,b): {c}; undecided {und}, of them instantiated {undi}, opaque units {op}; number of actions differs in {acts} units; bits differ in {len(dis)}')
        json.dump(dis,open(f'k5604.{l}.json','w'),indent=1)
        for x in dis[:12]: print('  ',x)
