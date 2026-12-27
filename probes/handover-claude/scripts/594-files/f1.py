"""F1 of WP-594: does the kept overload h(A) still publish a changed value? usage: f1.py <tag> <slip> <mode: lad5|lad|ord|eng>"""
import os,sys,subprocess,json,shutil,re
tag,slip,mode=sys.argv[1:4]
W="#define WRAP(...) __VA_ARGS__ extern const char *const s = #__VA_ARGS__;\n"
A="namespace legacy { struct A { int x; }; }\nnamespace legacy { template <class T> int h(T) { return 2; } }\n"
T="template <class T> int c(T a) { return h(a); }\nint main() { return c(legacy::A{1}) - 1; }\n"
P={
 'macro':(W+A+"#define BOTH namespace legacy { struct Z { int q; }; int h(A); } WRAP(namespace legacy { int h(A) { return 1; } })\nBOTH\n"+T,''),
 'macro-externC':(W+A+"#define BOTH namespace legacy { struct Z { int q; }; extern \"C\" int h(A); } WRAP(namespace legacy { extern \"C\" int h(A) { return 1; } })\nBOTH\n"+T,''),
 'macro-three':(W+A+"#define BOTH namespace legacy { struct Z { int q; }; } namespace legacy { int h(A); } WRAP(namespace legacy { int h(A) { return 1; } })\nBOTH\n"+T,''),
 'macro-noZ':(W+A+"#define BOTH namespace legacy { int h(A); } WRAP(namespace legacy { int h(A) { return 1; } })\nBOTH\n"+T,''),
 'no-macro':(A+"namespace legacy { int h(A) { return 1; } }\n"+T,'stay legacy::h(legacy::A)\n'),
 'control':(A+"namespace legacy { int h(A) { return 1; } }\n"+T,''),
}
FL={'lad5':['--site-ladders','--judge-rounds','5'],'lad':['--site-ladders'],'ord':[],'eng':['--judged-control','--judge-rounds','40']}[mode]
def value(cc,std,f):
    r=subprocess.run([cc,'-w','-std='+std,f,'-o','x'],capture_output=True,text=True)
    return subprocess.run(['./x']).returncode if r.returncode==0 else 'CE '+r.stderr[:120]
for std in ('c++17','c++23'):
  for n,(src,pol) in P.items():
    d=f'$BUILD/scratch/f1/w/{tag}-{mode}-{std}-{n}'; shutil.rmtree(d,ignore_errors=True); os.makedirs(d+'/src'); os.chdir(d)
    open('src/m.cpp','w').write(src); open('policy','w').write(pol)
    json.dump([{'directory':d+'/src','file':d+'/src/m.cpp','arguments':['clang++-19','-std='+std,'-c',d+'/src/m.cpp']}],open('cdb.json','w'))
    pre=[value(c,std,'src/m.cpp') for c in ('clang++-19','g++-14')]
    r=subprocess.run(['timeout','300',slip,'migrate','run',*FL,'--from','legacy','--to','acme','-j','1','--db','cdb.json','--owned','src','--closed-world',*(['--policy','policy'] if pol else []),'--store','store','--summary','s.json','--relative-to','src','--patch','p'],capture_output=True,text=True,env={**os.environ,'SLIP_HARNESS':'1'})
    open('out.txt','w').write(r.stdout+r.stderr)
    pub=os.path.exists('p') and os.path.getsize('p')>0; post='-'
    if pub:
      shutil.copytree('src','img'); subprocess.run(['patch','-s','-p0','-d','img','-i',d+'/p'],check=True); post=[value(c,std,'img/m.cpp') for c in ('clang++-19','g++-14')]
    s=json.load(open('s.json')) if os.path.exists('s.json') else {}
    bad = pub and post!=pre
    print(tag,mode,std,f'{n:14}','PUBLISHED' if pub else 'nothing  ','exit',r.returncode,s.get('stop_reason'),'before',pre,'after',post,'<<< WRONG' if bad else '',(r.stderr[-200:].replace('\n',' ') if not s else ''),flush=True)
