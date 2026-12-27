"""case (a): is a reader with no edit in its files (it never says `legacy`) refused by a direct finding?"""
import os,subprocess,json,shutil,sys
JR=os.environ.get('JR','--judge-rounds 3').split()
ONLY=os.environ.get('ONLY','').split()
S=os.environ.get('SLIP','$BUILD/target/472f/debug/slip')
M='''namespace legacy { inline int other(int x){return x+1;} struct T{int a;}; enum E{e1}; inline int v=3; using I=int; template<class U> struct V{U u;}; static int st(){return 1;} }
namespace legacy { template<class T> int pick(T t) { return int(t); }
int pick(int t) { return t; } }
template<class T> int call(T t) { return legacy::pick(t); }
int instantiate() { return call(42); }
int main(){ legacy::T t{1}; legacy::V<int> w{2}; legacy::I i=1; return legacy::other(t.a)+legacy::v+int(legacy::e1)+w.u+i+legacy::st(); }
'''
C={
'fn_other_body':'namespace acme { inline int other(int x){return x*2;} }\nint c(){return acme::other(1);}\n',
'fn_same_body':'namespace acme { inline int other(int x){return x+1;} }\nint c(){return acme::other(1);}\n',
'fn_declared':'namespace acme { int other(int); }\nint c(){return acme::other(1);}\n',
'fn_overload':'namespace acme { inline int other(long x){return 2;} }\nint c(){return acme::other(1L);}\n',
'fn_static':'namespace acme { static int st(){return 5;} }\nint c(){return acme::st();}\n',
'type':'namespace acme { struct T{long b;}; }\nlong c(){return acme::T{1}.b;}\n',
'enum':'namespace acme { enum E{e1=7}; }\nint c(){return acme::e1;}\n',
'var':'namespace acme { inline int v=9; }\nint c(){return acme::v;}\n',
'alias':'namespace acme { using I=long; }\nacme::I c(){return 1;}\n',
'tmpl':'namespace acme { template<class U> struct V{U u; int k;}; }\nint c(){return acme::V<int>{1,2}.k;}\n',
'pick':'namespace acme { template<class T> int pick(T t){return 9;} }\nint c(){return acme::pick(1);}\n',
'empty_ns':'namespace acme { }\nint c(){return 1;}\n',
'directive':'namespace acme { }\nusing namespace acme;\nint c(){return 1;}\n',
'nsalias':'namespace acme { }\nnamespace q=acme;\nint c(){return 1;}\n',
'nested':'namespace acme { namespace d { inline int z(){return 1;} } }\nusing namespace acme::d;\nint c(){return z();}\n',
'anon':'namespace acme { namespace { int other(int){return 4;} } }\nint c(){return acme::other(1);}\n',
'dir_used':'namespace acme { inline int z(){return 1;} }\nusing namespace acme;\nint c(){return z();}\n',
'both_empty':'namespace acme { }\nnamespace legacy { }\nint c(){return 1;}\n',
'comment':'// a\nint c(){return 1;}\n',
'friend':'namespace acme { struct F{ friend int other(int); }; }\nint c(){return 1;}\n',
'spec':'template<class U> struct W; namespace acme { struct T{long b;}; } template<> struct W<acme::T>{int q;};\nint c(){return W<acme::T>{3}.q;}\n',
'str':'namespace acme { struct T{long b;}; }\nconst char*c(){ return __PRETTY_FUNCTION__; } template<class U> const char*n(){return __PRETTY_FUNCTION__;} const char*k(){return n<acme::T>();}\n',
}
for std in sys.argv[1:] or ['c++20']:
  for n,c in C.items():
    if ONLY and n not in ONLY: continue
    d=f'$BUILD/631r/a/{n}-{std}'
    if os.path.isdir(d): shutil.rmtree(d)
    os.makedirs(d+'/src'); open(d+'/src/m.cpp','w').write(M); open(d+'/src/c.cpp','w').write(c)
    json.dump([dict(directory=d+'/src',file=f'{d}/src/{u}',command=f'clang++-19 -std={std} -c {u}') for u in('m.cpp','c.cpp')],open(d+'/cdb.json','w'))
    env={k:v for k,v in os.environ.items() if k not in('MAKEFLAGS','JOBSERVER_FIFO','SLIP_JOBSERVER_FIFO')}; env['SLIP_HARNESS']='1'
    r=subprocess.run([S,'migrate','run','-j','1','--from','legacy','--to','acme',*JR,'--db',d+'/cdb.json','--owned',d+'/src','--store',d+'/store','--summary',d+'/s.json','--patch',d+'/p.patch','--rounds-dir',d+'/rounds'],capture_output=True,text=True,env=env)
    if r.returncode: print(std,n,'RC',r.returncode,r.stderr[-300:]); continue
    s=json.load(open(d+'/s.json')); rej=[]
    for x in s['rounds']:
        p=x.get('publication') or {}
        for q in p.get('rejected') or []: rej.append((x['round'],q.get('main_file') if isinstance(q,dict) else q))
    print(std,n,s['stop_reason'],'rounds',len(s['rounds']),'judge passes',len(s.get('judge_passes') or []),'rejected',rej,'other moved' if 'acme::other(t' in open(d+'/p.patch').read() else 'other stays',flush=True)
