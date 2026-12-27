import sys,os,json,subprocess,shutil
sys.argv=['p.py','-b','$BUILD/622-scratch/r4/slip-sw','-t','r4-hand']+sys.argv[1:]
os.environ['CASES']='casesf10'; os.environ['GCC13']='1'
src=open('$BUILD/622-scratch/r4/p.py').read().split('\njobs=')[0]; exec(src)
B=a.b; R=S+'/p-r4-hand'
E={
 'as published':lambda t:t,
 'legacy::w':lambda t:t.replace('V = w(','V = legacy::w(').replace('return w(t)','return legacy::w(t)'),
 '::legacy::w':lambda t:t.replace('V = w(','V = ::legacy::w(').replace('return w(t)','return ::legacy::w(t)'),
 'using in body':lambda t:t.replace('return w(t)','using legacy::w; return w(t)'),
 'w moved (main)':None}
def verify(w,img,decl):
    subprocess.run([B,'verify','--plan',w['plan'],'--store',w['st'],'--declared',decl,'--root',w['src'],'--post',img,'-j','1','--findings','20','--report',img+'.json'],capture_output=True,text=True)
    r=json.load(open(img+'.json')); fs=[]
    def walk(o):
        if isinstance(o,dict):
            if 'kind' in o and 'name' in o and isinstance(o.get('kind'),str): fs.append(o['kind']+' '+str(o['name']))
            for v in o.values(): walk(v)
        elif isinstance(o,list):
            for v in o: walk(v)
    walk(r); return r['verdict'],sorted(set(fs))[:6]
base0=lambda n:n.replace('old-only','dest')
for std in a.s.split(','):
  for n in a.case:
    os.environ['T622_OLD']='1'; a.t='r4-hand'
    if 'old-only' in n:
        keep=CASES[n]; CASES[n]=CASES[base0(n)]; run(n,std,'judged'); shutil.copy(f'{R}/{n}-{std}-judged/d.decl',f'{R}/{n}-{std}.decl'); CASES[n]=keep
    d=run(n,std,'judged'); w=f'{R}/{n}-{std}-judged'; srcd=w+'/src'
    q=subprocess.run([B,'parse','--db',w+'/compile_commands.json','--store',w+'/hst','--owned',srcd,'--readonly',srcd+'/dep','-j','1'],capture_output=True,text=True)
    W=dict(plan=next(l[5:] for l in q.stdout.splitlines() if l.startswith('plan ')),st=w+'/hst',src=srcd)
    tus=[f for f in CASES[n]['files'] if f.endswith('.cpp')]
    dec=f'{R}/{n}-{std}.decl' if 'old-only' in n else f'{R}/{n}-{std}-judged/d.decl'
    print('##',n,std,'end',d['stop'],'sources',{k:str(v)[:4] for k,v in d['before'].items() if 'warn' not in k})
    for name,f in E.items():
        if f is None: continue
        t=CASES[n]['files']['m.cpp']; g=lambda t:t
        L=t.split('\n'); i=next(i for i,l in enumerate(L) if 'extern "C"' in l)
        t='\n'.join(L[:i+1]+[l.replace('namespace legacy {','namespace acme {').replace('return legacy::g()','return acme::g()') for l in L[i+1:]]); t2=f(t)
        if name!='as published' and t2==t: continue
        img=w+'/h-'+name.replace(' ','_').replace(':','_'); shutil.rmtree(img,ignore_errors=True); shutil.copytree(srcd,img+'/src'); open(img+'/src/m.cpp','w').write(t2)
        v=value(img+'/src',tus,std)
        print('   %-14s'%name,'/'.join('x' if isinstance(v[k],str) else str(v[k]) for k in('clang19','gcc13','gcc14','gcc16')),*verify(W,img+'/src',dec) if os.path.exists(dec) else 'no declaration', next((str(x)[4:90] for x in v.values() if isinstance(x,str) and x[:2]=='NO'),''))
    shutil.rmtree(w+'/hst',ignore_errors=True)
