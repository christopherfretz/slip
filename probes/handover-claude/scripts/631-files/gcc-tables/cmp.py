import json,os,re,sys,subprocess,collections,io,contextlib
C='$BUILD/651-scratch/fin/all17.19/'
sys.path.insert(0,'$BUILD/651-scratch')
with contextlib.redirect_stdout(io.StringIO()): import dec
def census():
    b=open(C+'store/plans/'+os.listdir(C+'store/plans')[0],'rb').read(); hs=os.listdir(C+'units')
    pos=sorted((b.find(bytes.fromhex(h)),h) for h in hs); out={}
    for k,(p,h) in enumerate(pos):
        seg=b[p+32:pos[k+1][0] if k+1<len(pos) else len(b)]
        m=re.findall(rb'($BUILD/corpus/llvm/[^\x00-\x1f]*?\.(?:cpp|cc|cxx|c))\x00',seg); assert m,(h,seg[:200])
        out.setdefault(m[-1].decode(),[]).append(dec.dec(open(C+'units/'+h,'rb').read()))
    assert len(pos)==300 and all(len(v)==1 for v in out.values()),(len(out),)
    return {f:v[0] for f,v in out.items()}
def norm(s):
    s=s.replace('(anonymous namespace)','_anon').replace('[abi:cxx11]','').replace('operator()','operatorcall').replace('operator->','operatorarrow')
    s=re.sub(r'operator(<<=?|>>=?|<=>|<=?|>=?)',lambda m:'operator_'+''.join('l' if c=='<' else 'g' if c=='>' else 'e' for c in m[1]),s)
    s=re.sub(r"\{lambda\(.*?\)#\d+\}|'lambda\d*'\([^)]*\)|\(lambda\)",'LAM',s)
    o='';d=0
    for ch in s:
        if ch in'<([{': d+=1
        elif ch in'>)]}': d-=1
        elif not d: o+=ch
    o=re.sub(r'\bconst\b|&','',o).strip()
    o=o.split(' ')[-1] if ' ' in o else o
    return '::'.join(p for p in o.split('::') if p not in('__cxx11','_V2','__1',''))
def demangle(l):
    l=list(l); r=subprocess.run(['c++filt'],input='\n'.join(l)+'\n',capture_output=True,text=True).stdout.splitlines(); return dict(zip(l,r))
def load(p):
    R={}
    for l in open(p):
        r=json.loads(l)
        if isinstance(r,dict): R[(r['cc'],r['file'])]=r
    return R
if __name__=='__main__':
    cen=census(); R=load(sys.argv[1]); names=set()
    for r in R.values():
        if r['rc']==0: names|=set(r['refs'])|{'_Z'+g[4:] for g in r['guard']}|set(r['objs'])|{a for _,a in r['array']}|set(r['tls'])
    D=demangle(names); json.dump(D,open('dem.json','w'))
    ref=lambda vs:any(v['inst'] for v in vs) and len(vs)>1
    print('census refused',sum(ref(c[0]) for c in cen.values()))
    summ={}
    for cc in sorted({c for c,_ in R}):
        ok=miss=missnr=weaku=0; agg=collections.defaultdict(set); wk=collections.defaultdict(set); rev=collections.defaultdict(set); extra=collections.defaultdict(set); lg=collections.defaultdict(set); fn=collections.defaultdict(set); bad=[]; tl=collections.defaultdict(set); fl=[]
        for (c,f),r in R.items():
            if c!=cc: continue
            if r['rc']: bad.append((f,r['err'])); continue
            ok+=1; st,lo=cen[f]; isref=ref(st)
            cn=collections.Counter(norm(v['name']) for v in st)
            r['refs']={s:k for s,k in r['refs'].items() if not s.startswith('_ZZ')}; strong={s for s,k in r['refs'].items() if set(k)&{'store','arg0','atexit'}}; weak=set(r['refs'])-strong
            for g in r['guard']:
                (strong.add('_Z'+g[4:]) if not g.startswith('_ZGVZ') else None)
            gn=collections.Counter(norm(D[s]) for s in strong)
            m={n:k-cn[n] for n,k in gn.items() if k>cn[n]}
            for n in m: agg[n].add((f,isref))
            for s in weak:
                n=norm(D[s]); 
                if n not in cn: wk[n].add(f)
            for g in r['guard']:
                if g.startswith('_ZGVZ'):
                    n=norm(D['_Z'+g[4:]])
                    if n.split('::')[-1] not in {norm(v['name']).split('::')[-1] for v in lo}: lg[n].add(f)
            for n,k in cn.items():
                if gn[n]<k and n not in{norm(D[s]) for s in weak}: rev[(n,next((('inst ' if v['inst'] else 'ord ')+['runs','undecl','fn'][v['by']]) for v in st if norm(v['name'])==n))].add(f)
            for s in r['objs']:
                if '<' in D[s] and not s.startswith('_ZZ') and norm(D[s]) not in cn and norm(D[s]) not in gn: extra[norm(D[s])].add(f)
            for sec,a in r['array']:
                if not re.match(r'_GLOBAL__|__cxx_global_var|_*cxx_global',a) and norm(D[a]) not in cn: fn[D[a]].add(f)
            for a in r['tls']:
                if not a.startswith('__tls') and norm(D[a]) not in cn: tl[D[a]].add(f)
            if m: miss+=1; missnr+=not isref; fl.append((f,len(st),sum(v['inst'] for v in st),m))
        print(f'\n##### {cc}: read {ok}, not compiled {len(bad)}; units with a start the census does not name: {miss}, of these not refused: {missnr}')
        for x in fl: print('  UNIT',x[0].split('/src/')[-1],'| census starts',x[1],'instantiated',x[2],'| missing',sum(x[3].values()),list(x[3])[:3],'| refused with them:',x[2]>=1 and x[1]+sum(x[3].values())>=2)
        for b in bad: print('  BAD',b)
        def show(t,d,n=40): print(f'--- {t}: {len(d)} names'); [print('  ',len(u),k) for k,u in sorted(d.items(),key=lambda x:-len(x[1]))[:n]]
        show('MISSING in census',agg,80); show('weak refs',wk,60); show('guards of locals not in census locals',lg,30); show('init_array functions',fn); show('tls',tl); show('REVERSE census only',rev,60); show('template objects emitted, no start, census silent',extra,60)
