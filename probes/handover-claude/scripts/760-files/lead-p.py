import subprocess as sp,os,shutil,json,concurrent.futures as cf
env={k:v for k,v in os.environ.items() if k not in('MAKEFLAGS','CARGO_MAKEFLAGS','JOBSERVER_FIFO')}; env['SLIP_HARNESS']='1'
CC=('clang++-19','g++-13','g++-14')
P={
'A+other':('#pragma once\nnamespace acme { int g(int); inline int h() { return g(1); } }\n','#include "d.h"\nnamespace legacy { int g(int) { return 3; } struct Other { int v = 4; }; int other() { return Other().v; } }\nint main() { return legacy::g(0) + legacy::other(); }\n'),
'B1':('#pragma once\nnamespace acme { struct V { int v; operator int() const { return v; } }; template <class E> V operator|(E, E) { return V{2}; } }\n','#include "d.h"\nnamespace legacy { enum E { a = 1, b = 1 }; inline int f() { return a | b; } struct Other { int v = 4; }; int other() { return Other().v; } }\nint main() { return legacy::f() + 10 * legacy::other(); }\n'),
'range in template':('#pragma once\nnamespace acme { inline int x[1] = {2}; template <class T> const int *begin(const T &) { return x; } template <class T> const int *end(const T &) { return x + 1; } }\n','#include "d.h"\nnamespace legacy { struct B { }; struct R : B { }; inline int y[1] = {1}; inline const int *begin(const B &) { return y; } inline const int *end(const B &) { return y + 1; } }\ntemplate <class T> int sum(const T &r) { int s = 0; for (int i : r) s += i; return s; }\nint main() { return sum(legacy::R()); }\n'),
'range plain':('#pragma once\nnamespace acme { inline int x[1] = {2}; template <class T> const int *begin(const T &) { return x; } template <class T> const int *end(const T &) { return x + 1; } }\n','#include "d.h"\nnamespace legacy { struct B { }; struct R : B { }; inline int y[1] = {1}; inline const int *begin(const B &) { return y; } inline const int *end(const B &) { return y + 1; } }\nint main() { legacy::R r; int s = 0; for (int i : r) s += i; return s; }\n'),
}
M=(('eng',['--judged-control','--judge-rounds','40']),('lad',['--site-ladders','--judge-rounds','20']),('ord',[]))
def val(d):
    o=[]
    for c in CC:
        r=sp.run([c,'-w','-std=c++20','-I'+d+'/dep',d+'/own/a.cpp','-o',d+'/x'],capture_output=True); o.append(sp.run([d+'/x']).returncode if r.returncode==0 else 'CE/link')
    return o

P['range plain']=(P['range plain'][0],'#include "d.h"\nnamespace legacy { struct B { }; struct R : B { }; inline int y[1] = {1}; inline const int *begin(const B &) { return y; } inline const int *end(const B &) { return y + 1; } struct Other { int v = 4; }; int other() { return Other().v; } }\nint main() { legacy::R r; int s = 0; for (int i : r) s += i; return s + 10 * legacy::other(); }\n')
def one(k):
    n,b,slip,pol=k; d=f'{os.getcwd()}/w2/{n}-{b}-{"_".join(pol)}'.replace(' ','_'); shutil.rmtree(d,ignore_errors=True); os.makedirs(d+'/own'); os.makedirs(d+'/dep')
    open(d+'/dep/d.h','w').write(P[n][0]); open(d+'/own/a.cpp','w').write(P[n][1])
    json.dump([{'directory':d,'file':d+'/own/a.cpp','arguments':['clang++-19','-std=c++20','-I'+d+'/dep','-c',d+'/own/a.cpp']}],open(d+'/c.json','w'))
    open(d+'/pol','w').write(''.join(f'stay legacy::{x}\n' for x in pol))
    a=['--judged-control','--judge-rounds','40']+(['--policy',d+'/pol'] if pol else [])
    v=val(d); r=sp.run([slip,'migrate','run','--db',d+'/c.json','--from','legacy','--to','acme','--owned',d+'/own','--readonly',d+'/dep','--closed-world','--store',d+'/st','-j','1','--patch',d+'/p','--summary',d+'/q','--relative-to',d,*a],env=env,capture_output=True,text=True)
    try: q=json.load(open(d+'/q'))['stop_reason']
    except Exception: q=r.stderr[-150:]
    w='nothing'
    if os.path.exists(d+'/p') and os.path.getsize(d+'/p'):
        sp.run(['patch','-s','-p0','-i',d+'/p'],cwd=d); w=val(d); t=open(d+'/own/a.cpp').read(); import re
        # which names are inside acme now
        sec=''.join(m for m in re.findall(r'namespace acme \{(.*?)(?=namespace legacy|namespace acme|int main)',t,re.S)); w=f'{w} in acme: '+','.join(x for x in('Other','other','int g','enum E','int f','struct R','struct B','begin') if x in sec)
    return f'{n} | {b} | stay {pol} | before {v} | {q} | after {w}'
S={'main':'$BUILD/764-scratch/slip-main-daaebf90b6','477':'$BUILD/target/726/release/slip'}
J=[('A+other',b,S[b],()) for b in S]+[('B1',b,S[b],()) for b in S]+[('B1','477',S['477'],x) for x in(('E',),('f',))]+[('range plain','477',S['477'],x) for x in((),('R','B'),('R','B','begin','end'))]
with cf.ThreadPoolExecutor(5) as ex:
    for r in ex.map(one,J): print(r,flush=True)
