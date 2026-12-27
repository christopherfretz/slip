"""abs.py <slip> [slip...]: programs of repro-gate (llvm => mason; dep.h read-only): values g++-14 / g++16 and what each mode publishes."""
import json,os,pathlib,shutil,subprocess,sys
R=pathlib.Path('$NOTES/617-files/repro-gate'); O=pathlib.Path('$BUILD/617-scratch/abs'); G='$BUILD/gcc16/g++-16'
ENV={k:v for k,v in os.environ.items() if k not in('MAKEFLAGS','CARGO_MAKEFLAGS','JOBSERVER_FIFO','SLIP_JOBSERVER_FIFO')}; ENV['SLIP_HARNESS']='1'
sh=lambda c,w: subprocess.run(['nice','-n','10','timeout','300',*map(str,c)],cwd=w,capture_output=True,text=True,env=ENV)
def one(slip,n,m,x,std):
    w=O/f'{n}-{m}'; shutil.rmtree(w,ignore_errors=True); (w/'s').mkdir(parents=True); (w/'ro').mkdir(); shutil.copy(R/n/'m.cpp',w/'s'); shutil.copy(R/n/'dep.h',w/'ro')
    f=['-std='+std,*(['-freflection'] if std=='c++26' else []),'-w','-I'+str(w/'ro')]; cc=G if std=='c++26' else 'g++-14'
    def val(d): q=sh([cc,*f,d/'m.cpp','-o',w/'x'],w); return 'NB' if q.returncode else sh([w/'x'],w).returncode
    (w/'cdb.json').write_text(json.dumps([{'directory':str(w/'s'),'file':'m.cpp','arguments':[cc,*f,'-c','m.cpp']}]))
    q=sh([slip,'migrate','run','--closed-world','--db','cdb.json','--from','llvm','--to','mason','--owned','s','--readonly','ro','--store','st','-j','1','--patch','p','--summary','j','--relative-to','s',*x],w)
    j=json.loads((w/'j').read_text()) if (w/'j').exists() else {}; p=(w/'p').read_text() if (w/'p').exists() else ''; v=val(w/'s'); r='nothing'
    if p.strip(): shutil.copytree(w/'s',w/'i'); subprocess.run(['patch','-p0','-s','-d',w/'i'],input=p,text=True); r=f'PUBLISHED {val(w/"i")}'
    pub=j.get('publication') or {}; rows=[(k,[(y.get('findings'),y.get('causes')) for y in pub.get(k,[])]) for k in('rejected','published_not_verified') if pub.get(k)]
    return f'{n:28} {std} {m}: before {v} -> {r}  stop={j.get("stop_reason")} {rows}'+(' '+q.stderr[-200:] if not j else '')
if __name__=='__main__':
    for s in sys.argv[1:]:
        print('==',s)
        for n in sorted(os.listdir(R)):
            for std in(['c++26'] if n[0] in 'hk' else ['c++20','c++23']):
                for m,x in(('ord',[]),('lad',['--site-ladders'])): print(one(s,n,m,x,std),flush=True)
