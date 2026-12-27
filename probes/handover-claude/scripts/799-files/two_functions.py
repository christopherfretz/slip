import re,sys,os,subprocess,json,shutil
src=open('$BUILD/wt/799u/crates/slip_cli/tests/migrate_run/derived_rows/recorded_part_differs.txt').read()
B,tag=sys.argv[1:3]; D=os.path.dirname(os.path.abspath(__file__))
env={k:v for k,v in os.environ.items() if k not in('MAKEFLAGS','CARGO_MAKEFLAGS','JOBSERVER_FIFO')}; env.update(SLIP_HARNESS='1',SLIP_MUT_ADL='none')
def value(d,cc,std):
    r=subprocess.run([cc,'-std=c++'+std,'-w','-I',d,d+'/own/m.cpp','-o',d+'/a.out'],capture_output=True,text=True)
    return subprocess.run([d+'/a.out']).returncode if r.returncode==0 else 'no compile '+r.stderr[:150]
for std in ('17','20','23'):
    n='string_two_functions_'+std
    b=re.search(r'^//== '+n+r' .*?\n(.*?)(?=^//== |\Z)',src,re.S|re.M)
    if not b: print(n,'absent'); continue
    parts=re.split(r'^//-- (.*)\n',b[1],flags=re.M)[1:]
    for cc in ('/usr/bin/clang++-19','/usr/bin/g++-13'):
        w=f'{D}/{tag}-{std}-{os.path.basename(cc)}'; shutil.rmtree(w,ignore_errors=True)
        for f,t in zip(parts[::2],parts[1::2]):
            p=os.path.normpath(w+'/own/'+(f.replace('../dep.h','../'+n+'_dep.h') if f=='../dep.h' else f)); os.makedirs(os.path.dirname(p),exist_ok=True); open(p,'w').write(t)
        os.makedirs(w+'/dep',exist_ok=True)
        json.dump([{'directory':w,'file':w+'/own/m.cpp','arguments':[cc,'-std=c++'+std,'-I'+w,'-c',w+'/own/m.cpp']}],open(w+'/cdb.json','w'))
        was=value(w,cc,std)
        r=subprocess.run([B,'migrate','run','--db','cdb.json','--from','llvm::sys','--to','llvm::msys','--owned','own','--readonly',n+'_dep.h','--closed-world','--placement-assumptions','--compiler',cc+'='+cc,'--store','st','-j','2','--patch','p','--summary','q','--relative-to',w,'--judged-control','--judge-rounds','40'],cwd=w,env=env,capture_output=True,text=True)
        size=os.path.getsize(w+'/p') if os.path.exists(w+'/p') else -1
        now='-'
        if size>0: subprocess.run(['patch','-s','-p0','-i','p'],cwd=w); now=value(w,cc,std)
        print(tag,std,os.path.basename(cc),'rc',r.returncode,'patch',size,'value',was,'->',now,'|',(r.stdout+r.stderr).strip().split('\n')[-1][:200])
