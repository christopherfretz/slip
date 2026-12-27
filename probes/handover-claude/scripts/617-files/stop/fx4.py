"""fx.py <old slip> <new slip>: every fixture program alone, ordinary / ladders, old gate vs new."""
import json,os,pathlib,re,shutil,subprocess,sys
from concurrent.futures import ThreadPoolExecutor as T
D=pathlib.Path('$BUILD/wt/617u/crates/slip_cli/tests/migrate_run/derived_rows'); O=pathlib.Path('$BUILD/617-scratch/fx4')
ENV={k:v for k,v in os.environ.items() if k not in('MAKEFLAGS','CARGO_MAKEFLAGS','JOBSERVER_FIFO','SLIP_JOBSERVER_FIFO')}; ENV['SLIP_HARNESS']='1'
P=[]
for f in ('order_unit','published_not_verified'):
    for b in re.split(r'^//== ',(D/(f+'.txt')).read_text(),flags=re.M)[1:]:
        h,_,r=b.partition('\n'); n,std,*_=h.split(); fs={}
        parts=re.split(r'^//-- (.*)$',r,flags=re.M)
        for a,c in zip(parts[1::2],parts[2::2]): fs[a.strip().split()[0].replace('../dep.h',f'../{n}_dep.h')]=c
        if not fs: fs={'m.cpp':r}
        P.append((n,std,fs))
R=[('refl-elsewhere-in-the-edited-reader','c++26',{'m.cpp':'constexpr auto r = ^^int;\nnamespace llvm::sys { inline int f() { return 7; } }\nint main() { return llvm::sys::f(); }\n'}),
('refl-in-another-reader','c++26',{'m.cpp':'namespace llvm::sys { inline int f() { return 7; } }\nint g();\nint main() { return llvm::sys::f() + g(); }\n','b.cpp':'constexpr auto r = ^^int;\nint g() { return 0; }\n'}),
('vla-elsewhere-in-the-edited-reader','c++20',{'m.cpp':'inline int v(int n) { int (*a)[n] = 0; return a != 0; }\nnamespace llvm::sys { inline int f() { return 7; } }\nint main() { return llvm::sys::f() + v(1); }\n'})]
def one(a):
    (n,std,fs),(tag,slip),(m,x)=a; w=O/f'{n}-{tag}-{m}'; shutil.rmtree(w,ignore_errors=True); (w/'s').mkdir(parents=True)
    for k,v in fs.items(): (w/'s'/k).write_text(v)
    cc='$BUILD/gcc16/g++-16' if std=='c++26' else 'clang++'; fl=['-std='+std]+(['-freflection'] if std=='c++26' else [])
    (w/'cdb.json').write_text(json.dumps([{'directory':str(w/'s'),'file':k,'arguments':[cc,*fl,'-c',k]} for k in fs if k.endswith('.cpp')]))
    q=subprocess.run(['nice','-n','10','timeout','300',slip,'migrate','run','--db','cdb.json','--from','llvm::sys','--to','llvm::msys','--owned','s','--store','st','-j','1','--patch','p','--summary','j','--relative-to','s',*x,*[y for k in fs if k.endswith('.h') for y in ('--readonly',str((w/'s'/k).resolve()))]],cwd=w,capture_output=True,text=True,env=ENV)
    if q.returncode or not (w/'j').exists(): return 'EXIT%d %s'%(q.returncode,q.stderr[-120:])
    t=(w/'j').read_text(); c=sorted(set(re.findall(r'"(unsupported [^" ]+)',t))); pub=bool((w/'p').read_text().strip()) if (w/'p').exists() else False
    return ('pub' if pub else '-')+('' if tag=='old' else ' '+','.join(c)+(' [part_not_written]' if 'part_not_written' in t else ''))
if __name__=='__main__':
    B=[('old',sys.argv[1]),('new',sys.argv[2])]; M=[('ord',[]),('lad',['--site-ladders'])]
    J=[(p,b,m) for p in R+P for b in B for m in M]
    with T(4) as e:
        for i,r in enumerate(zip(*[iter(e.map(one,J))]*4)): print(f'{(R+P)[i][0]:38} old {r[0]}/{r[1]}  new {r[2]} / {r[3]}',flush=True)
    print('DONE')
