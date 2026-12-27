# one file with two independent things: a part without a form, and a plain function; another file with a plain function
import pathlib,json,subprocess,os,shutil
env={'SLIP_HARNESS':'1',**{k:v for k,v in os.environ.items() if k not in('MAKEFLAGS','CARGO_MAKEFLAGS','JOBSERVER_FIFO','SLIP_JOBSERVER_FIFO')}}
PART={'vla':'inline int h() { int n = 2; int a[n]; (void)sizeof(a); return 7; }','closure':'inline int h() { decltype([] { return 7; }) l; return l(); }','closure-tmpl':'template <class T> int k(T) { decltype([] { return 7; }) l; return l(); } inline int h() { return k(1); }','dtor':'template <class T> int k(T t) { struct L { T z; ~L() = default; }; return 7; } inline int h() { return k(1); }','none':'inline int h() { return 7; }'}
for n,p in PART.items():
    for b in('slip-engb','slip-engu'):
        w=pathlib.Path('$BUILD/617-scratch/two')/n/b; shutil.rmtree(w,ignore_errors=True); (w/'s').mkdir(parents=True)
        (w/'s/m.cpp').write_text(f'namespace legacy {{ {p} }}\nnamespace legacy {{ inline int other() {{ return 1; }} }}\nint far();\nint main() {{ return legacy::h() + legacy::other() + far(); }}\n')
        (w/'s/b.cpp').write_text('namespace legacy { inline int apart() { return 2; } }\nint far() { return legacy::apart(); }\n')
        (w/'c.json').write_text(json.dumps([dict(directory=str(w/'s'),file=f,arguments=['clang++','-std=c++23','-w','-c',f]) for f in('m.cpp','b.cpp')]))
        subprocess.run([f'$BUILD/617-scratch/{b}','migrate','run','--judged-control','--judge-rounds','40','--db','c.json','--from','legacy','--to','acme','--owned','s','--store','st','-j','1','--patch','p','--summary','j','--relative-to','s'],cwd=w,env=env,capture_output=True)
        j=json.loads((w/'j').read_text()); shutil.rmtree(w/'st')
        print(n,b,j['stop_reason'],'changed',[x if isinstance(x,str) else x.get('path') for x in j['changed_files']],[ (pathlib.Path(x['main']).name,x['findings'],x['causes']) for r in j['rounds'] for x in r['publication']['rejected']])
