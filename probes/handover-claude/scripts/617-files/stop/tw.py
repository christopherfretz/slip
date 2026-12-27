"""tw.py: right program and wrong twin of each of the 22; old gate and state (a). Values clang++-19/g++-14."""
import json,os,pathlib,re,shutil,subprocess,sys
sys.path.insert(0,'$BUILD/617-scratch'); from concurrent.futures import ThreadPoolExecutor as T
W=pathlib.Path('$BUILD/617-scratch/tw'); ENV={k:v for k,v in os.environ.items() if k not in('MAKEFLAGS','CARGO_MAKEFLAGS','JOBSERVER_FIFO','SLIP_JOBSERVER_FIFO')}; ENV['SLIP_HARNESS']='1'
sh=lambda c,w: subprocess.run(['nice','-n','10','timeout','200',*map(str,c)],cwd=w,capture_output=True,text=True,env=ENV)
def run(n,std,src,slip,m,ro=None,fl=(),val=None,frm='llvm::sys',to='llvm::msys'):
    w=W/f'{n}.{std}.{m}.{pathlib.Path(slip).parts[3] if "target" in slip else "a"}'; shutil.rmtree(w,ignore_errors=True); (w/'s').mkdir(parents=True); (w/'ro').mkdir(); (w/'s/m.cpp').write_text(src)
    for k,t in (ro or {}).items(): (w/'ro'/k).write_text(t)
    f=['-std='+std,'-w','-I'+str(w/'ro'),*fl]
    def value(d):
        r=[]
        for c in('clang++-19','g++-14'): q=sh([c,*f,d/'m.cpp','-o',w/'x'],w); r.append('NB' if q.returncode else str(sh([w/'x'],w).returncode))
        return '/'.join(r)
    val=val or value
    (w/'cdb.json').write_text(json.dumps([{'directory':str(w/'s'),'file':'m.cpp','arguments':['clang++',*f,'-c','m.cpp']}]))
    q=sh([slip,'migrate','run','--db','cdb.json','--from',frm,'--to',to,'--owned','s','--readonly','ro','--store','st','-j','1','--patch','p','--summary','j','--relative-to','s',*(['--site-ladders'] if m=='lad' else [])],w)
    j=json.loads((w/'j').read_text()) if (w/'j').exists() else {}; p=(w/'p').read_text() if (w/'p').exists() else ''; r='nothing'
    if p.strip(): shutil.copytree(w/'s',w/'i'); subprocess.run(['patch','-p0','-s','-d',w/'i'],input=p,text=True); r='PUB '+val(w/'i')
    rj=[(z[:3],y.get('findings'),y.get('causes')) for x in j.get('rounds',[])[:1] for z in('rejected','published_not_verified') for y in (x.get('publication') or {}).get(z,[])]
    return f'{val(w/"s")} -> {r} {rj}{q.stderr[-200:] if q.returncode else ""}'
if __name__=='__main__':
    import fx
    P=[(n,s,f['m.cpp']) for n,s,f in fx.P if n[:3] in('ind','lam') and 'param' not in n and not n.endswith('_23')]
    J=[]
    for n,s,t in P: J+=[(n,s,t,'right'),(n,s,re.sub(r'\b(int|inline int) k\(const','int f(const',t.replace('inline int k(const llvm','int zz(const llvm')) if n[:3]!='ind' else t,'wrong')]
    G='$BUILD/target/617g/release/slip'
    with T(5) as e:
        for (n,s,t,k),r in zip(J,e.map(lambda a: run(a[0]+'.'+a[3],a[1],a[2],G,'ord'),J)): print(f'{n:24} {k}: {r}',flush=True)
    print('DONE')
