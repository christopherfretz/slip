import subprocess,pathlib,shutil,json,os,sys
T=pathlib.Path(sys.argv[1]); env={k:v for k,v in os.environ.items() if k not in('MAKEFLAGS','CARGO_MAKEFLAGS','SLIP_JOBSERVER_FIFO','JOBSERVER_FIFO')}; env['SLIP_HARNESS']='1'
B={'main':'$BUILD/target/617m/release/slip','partB':'$BUILD/target/631b/debug/slip'}
def val(d,cc,s):
    r=subprocess.run([cc,'-w','-std=c++'+s,'-I../dep','m.cpp','-o','a.x'],cwd=d,capture_output=True,text=True)
    return subprocess.run(['./a.x'],cwd=d).returncode if r.returncode==0 else 'ERR'
for s in ('17','20','23'):
    for b,exe in B.items():
        for m,x in (('ord',[]),('lad',['--site-ladders','--judge-rounds','10'])):
            w=T/f'{b}-{s}-{m}'; shutil.rmtree(w,ignore_errors=True); (w/'s').mkdir(parents=True); shutil.copytree(T/'ro',w/'dep'); shutil.copy(T/'m0.cpp',w/'s/m.cpp')
            (w/'cdb.json').write_text(json.dumps([{'directory':str(w/'s'),'file':str(w/'s/m.cpp'),'arguments':['clang++-19','-std=c++'+s,'-I../dep','-c','m.cpp']}]))
            r=subprocess.run([exe,'migrate','run','--closed-world','--db','cdb.json','--from','legacy','--to','acme','--owned','s','--readonly','dep','--store','st','-j','1','--patch','p.patch','--summary','sum.json','--relative-to','s',*x],cwd=w,env=env,capture_output=True,text=True,timeout=400)
            j=json.loads((w/'sum.json').read_text()) if (w/'sum.json').exists() else {}
            p=(w/'p.patch').read_text() if (w/'p.patch').exists() else ''
            out=f"{b} c++{s} {m} rc {r.returncode} stop={j.get('stop_reason')} verdicts={j.get('verdicts') or {k:j[k] for k in j if k in('verified','verified_by_outcome')}} "
            if p:
                shutil.copytree(w/'s',w/'i'); subprocess.run(['patch','-p0','-s','-d','i'],cwd=w,input=p,text=True)
                out+='PUBLISHED '+' '.join(f"{c}: {val(w/'s',c,s)}->{val(w/'i',c,s)}" for c in('clang++-19','g++-14'))
            else: out+='nothing published; '+(r.stderr.strip().split('\n')[-1][:160])
            print(out,flush=True)
