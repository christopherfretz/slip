"""clos.py <slip> <workers> [std,...] [name part]: closures in a written type or enumerator whose inside changes its meaning by the move legacy -> acme. Both modes; values by clang++-19 and g++-14."""
import json,os,pathlib,shutil,subprocess,sys
from concurrent.futures import ThreadPoolExecutor
ENV={k:v for k,v in os.environ.items() if k not in('MAKEFLAGS','CARGO_MAKEFLAGS','JOBSERVER_FIFO','SLIP_JOBSERVER_FIFO')}; ENV['SLIP_HARNESS']='1'
sh=lambda c,w: subprocess.run(['nice','-n','10','timeout','200',*map(str,c)],cwd=w,capture_output=True,text=True,env=ENV,errors='replace')
S='struct S { using tag = int; }; '
F=S+'constexpr int f(S, long) { return 7; } '; DF='template <class T> constexpr int f(T, int) { return 50; }'
R='struct R7 { char c[7]; }; struct R50 { char c[50]; };\n'
# channel: in legacy, in acme (read-only), outside before legacy, the body, outside after legacy
C={
'adl':(F,DF,'','return f(@S(), 0);',''),
'friend':('struct S { friend constexpr int f(S, long) { return 7; } }; ',DF,'','return f(@S(), 0);',''),
'default-template':(F,DF,'','return g(@S());','template <class T> constexpr int g(T t, int x = f(T(), 0)) { return x; }\n'),
'default-plain':(F+'constexpr int g(int x = f(S(), 0)) { return x; } ',DF,'','return legacy::g();',''),
'default-lambda':(F,DF,'','return [](int x = f(@S(), 0)) { return x; }();',''),
'using-decl':(S+'constexpr int f(long) { return 7; } ','constexpr int f(int) { return 50; }','','using legacy::f; return f(0);',''),
'using-dir':(S+'constexpr int f(long) { return 7; } ','constexpr int f(int) { return 50; }','','using namespace legacy; return f(0);',''),
'qualified':(S+'constexpr int f(long) { return 7; } ','constexpr int f(int) { return 50; }','','return legacy::f(0);',''),
'ns-alias':(S+'constexpr int f(long) { return 7; } ','constexpr int f(int) { return 50; }','','return L::f(0);','namespace L = legacy;\n'),
'ns-alias-inside':(S+'constexpr int f(long) { return 7; } ','constexpr int f(int) { return 50; }','','namespace L = legacy; return L::f(0);',''),
'nested':(F,DF,'','return [] { return f(@S(), 0); }();',''),
'nested-type':(F,DF,'','decltype([] { return f(@S(), 0); }) k; return k();',''),
'operator':(S+'constexpr int operator+(S, long) { return 7; } ','template <class T> constexpr auto operator+(T, int) -> decltype(typename T::tag(), 50) { return 50; }','','return @S() + 0;',''),
'deduced':(S+'constexpr R7 f(S, long) { return {}; } ','template <class T> constexpr R50 f(T, int) { return {}; }',R,'auto k = [] { return f(@S(), 0); }; return int(sizeof(k()));',''),
'sizeof':(S+'constexpr R7 f(S, long) { return {}; } ','template <class T> constexpr R50 f(T, int) { return {}; }',R,'return int(sizeof(f(@S(), 0)));',''),
'noexcept':(S+'constexpr int f(S, long) noexcept { return 7; } ','template <class T> constexpr int f(T, int) { return 7; }','','return noexcept(f(@S(), 0)) ? 7 : 50;',''),
'requires':(S+'constexpr int k(S) { return 0; } ','template <class T> constexpr int z(T) { return 0; }','template <class T> concept HZ = requires(T t) { z(t); };\n','return HZ<@S> ? 50 : 7;',''),
'range-for':('struct S { int a[1] = {7}; }; constexpr const int *begin(const S &s) { return s.a; } constexpr const int *end(const S &s) { return s.a + 1; } ','inline constexpr int d[1] = {50}; template <class T> constexpr const int *begin(T &) { return d; } template <class T> constexpr const int *end(T &) { return d + 1; }','','@S q; for (int x : q) return x; return 0;',''),
'targ':(F,DF,'template <int N> struct V { static constexpr int v = N; };\n','return V<f(@S(), 0)>::v;',''),
'class-name':(S,'struct Dep { int v = 50; };','struct Dep { int v = 7; };\n','return Dep().v;',''),
'class-size':(S,'struct Dep { char c[50]; };','struct Dep { char c[7]; };\n','return int(sizeof(Dep));',''),
'class-param':(S,'struct Dep { char c[50]; };','struct Dep { char c[7]; };\n','return [](Dep *p) { return int(sizeof(*p)); }(nullptr);',''),
'variable-name':(S,'inline constexpr int dep = 50;','inline constexpr int dep = 7;\n','return dep;',''),
'function-name':(S,'constexpr int dep() { return 50; }','constexpr int dep() { return 7; }\n','return dep();',''),
}
IN={'class-name','class-size','class-param','variable-name','function-name'}
# host: template?, standards, text; h() returns the value
A20='c++20 c++23'; A17='c++17 c++20 c++23'
H={
'local':(0,A20,'inline int h() { decltype([] { @E }) l; return l(); }'),
'alias':(0,A20,'using X = decltype([] { @E }); inline int h() { return X()(); }'),
'enum':(0,A17,'enum { ev = [] { @E }() }; inline int h() { return ev; }'),
'enum-local':(0,A17,'inline int h() { enum { ev = [] { @E }() }; return ev; }'),
'base':(0,A20,'struct Bs : decltype([] { @E }) {}; inline int h() { return Bs()(); }'),
'targ-local':(0,A20,'template <int N> struct W { static constexpr int v = N; }; inline int h() { return W<[] { @E }()>::v; }'),
'bound':(0,A17,'inline int h() { char c[([] { @E }())]; return int(sizeof(c)); }'),
'member':(0,A20,'struct M { decltype([] { @E }) l; }; inline int h() { return M().l(); }'),
'param':(0,A20,'inline int r(decltype([] { @E }) x) { return x(); } inline int h() { return r({}); }'),
'class-local-alias':(0,A20,'inline int h() { struct Lc { using X = decltype([] { @E }); }; return Lc::X()(); }'),
't-local':(1,A20,'template <class T> int t() { decltype([] { @E }) l; return l(); } inline int h() { return t<legacy::S>(); }'),
't-alias':(1,A20,'template <class T> using A = decltype([] { @E }); inline int h() { return A<legacy::S>()(); }'),
't-enum':(1,A17,'template <class T> int t() { enum { ev = [] { @E }() }; return ev; } inline int h() { return t<legacy::S>(); }'),
't-class':(1,A20,'template <class T> struct Tc { decltype([] { @E }) l; }; inline int h() { return Tc<legacy::S>().l(); }'),
't-class-alias':(1,A20,'template <class T> struct Tc { using X = decltype([] { @E }); }; inline int h() { return Tc<legacy::S>::X()(); }'),
't-default':(1,A20,'template <class T, class U = decltype([] { @E })> int t() { return U()(); } inline int h() { return t<legacy::S>(); }'),
't-variable':(1,A20,'template <class T> constexpr decltype([] { @E }) vt{}; inline int h() { return vt<legacy::S>(); }'),
'generic':(2,A20,'inline int h() { decltype([](auto x) { @E }) l; return l(legacy::S()); }'),
}
W=pathlib.Path('$BUILD/617-scratch/clos')
def progs(stds):
    for hn,(tm,sts,ht) in H.items():
        for cn,(lg,dep,pre,e,post) in C.items():
            for place in('in','out'):
                if place=='out' and cn in IN: continue
                for d in(('dep','plain') if tm and '@S' in e else ('plain',)):
                    s={('dep',1):'T',('dep',2):'decltype(x)'}.get((d,tm),'legacy::S')
                    h=ht.replace('@E',e.replace('@S',s))
                    body=f'namespace legacy {{ {lg}}}\n{post}'+(f'namespace legacy {{ {h} }}\nint main() {{ return legacy::h(); }}\n' if place=='in' else f'namespace app {{ {h} }}\nint main() {{ return app::h(); }}\n')
                    for std in sts.split():
                        if std in stds: yield f'{hn}.{cn}.{place}.{d}',std,f'#pragma once\nnamespace acme {{ {dep} }}\n',f'#include "../dep/d.h"\n{pre}{body}'
def one(a):
    (n,std,dep,main),slip,m=a; w=W/pathlib.Path(slip).name/f'{n}.{std}.{m}'; shutil.rmtree(w,ignore_errors=True); (w/'s').mkdir(parents=True); (w/'dep').mkdir(); (w/'dep/d.h').write_text(dep); (w/'s/m.cpp').write_text(main); f=['-std='+std,'-w']
    def val(d):
        r=[]
        for c in('clang++-19','g++-14'):
            q=sh([c,*f,d/'m.cpp','-o',w/'x'],w); r.append('NB' if q.returncode else str(sh([w/'x'],w).returncode))
        return '/'.join(r)
    pre=val(w/'s'); r=dict(name=n,std=std,mode=m,pre=pre)
    if '7' not in pre.split('/'): r['st']='bad'; shutil.rmtree(w); return r
    (w/'cdb.json').write_text(json.dumps([{'directory':str(w/'s'),'file':'m.cpp','arguments':['clang++',*f,'-c','m.cpp']}]))
    q=sh([slip,'migrate','run','--db','cdb.json','--from','legacy','--to','acme','--owned','s','--readonly','dep','--store','st','-j','1','--patch','p','--summary','j','--relative-to','s',*(['--site-ladders','--judge-rounds','20'] if m=='lad' else [])],w)
    j=json.loads((w/'j').read_text()) if (w/'j').exists() else {}; p=(w/'p').read_text() if (w/'p').exists() else ''; shutil.rmtree(w/'st',ignore_errors=True)
    r['stop']=j.get('stop_reason'); r['err']=q.stderr[-200:] if q.returncode else ''; r['pins']=(j.get('stayer_census') or {}).get('pinned_by_class')
    r['rej']=[(y.get('findings'),y.get('causes')) for x in j.get('rounds',[]) for y in (x.get('publication') or {}).get('rejected',[])]
    r['nv']=[(y.get('findings'),y.get('causes')) for x in j.get('rounds',[]) for y in (x.get('publication') or {}).get('published_not_verified',[])]
    if not p.strip(): r['st']='nothing'; return r
    i=w/'i'/'s'; shutil.copytree(w/'s',i); shutil.copytree(w/'dep',w/'i/dep'); subprocess.run(['patch','-p0','-s','-d',i],input=p,text=True,capture_output=True); r['post']=val(i)
    r['st']='same' if r['post']==pre else 'WRONG'; return r
if __name__=='__main__':
    slip,n=sys.argv[1:3]; stds=(sys.argv[3] if len(sys.argv)>3 else 'c++20').split(','); part=sys.argv[4] if len(sys.argv)>4 else ''; modes=(sys.argv[5] if len(sys.argv)>5 else 'ord,lad').split(',')
    P=[p for p in progs(stds) if part in p[0]]; print(len(P),'programs',flush=True)
    with ThreadPoolExecutor(int(n)) as e, open(f'$BUILD/617-scratch/clos-{pathlib.Path(slip).name}-{"-".join(stds)}.jsonl','a') as o:
        for r in e.map(one,[(p,slip,m) for m in modes for p in P]):
            o.write(json.dumps(r)+'\n'); o.flush()
            if r['st']=='WRONG': print('WRONG',r['name'],r['std'],r['mode'],r['pre'],'->',r['post'],r['nv'],flush=True)
    print('DONE')
