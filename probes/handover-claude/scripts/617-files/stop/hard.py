"""hard.py <label> <slip> <J> [modes] [name part]: patterns with an unrecorded part x where the wrong call is x where the instantiation is. One JSON line per run.
w: the call that a header not owned takes over (7 -> 50 when wrong). f: a call whose set the same header widens and that means the same."""
import json,os,pathlib,shutil,subprocess,sys
from concurrent.futures import ThreadPoolExecutor
CC=os.environ.get('CXX','/usr/bin/clang++-19'); env=dict(os.environ,SLIP_HARNESS='1')
def sh(*a,**k): return subprocess.run([str(x) for x in a],capture_output=True,text=True,env=env,errors='replace',timeout=600,**k)
DEP='#pragma once\nnamespace acme {{ struct U {{}}; constexpr int f(U) {{ return 50; }} {w} }}\n'
WR='template <class T, class = void> constexpr int w(T, int) { return 50; }'
BASE='namespace legacy { struct S {}; constexpr int f(S) { return 0; } template <class T> constexpr int w(T, long) { return 7; } template <int N> struct V { static constexpr int v = N; };\n'
L20='c++20 c++23'; A='c++17 c++20 c++23'
# body: statements, standards, may it be constexpr
B={
'out_vla':('int n = 2; int a[n]; (void)sizeof(a); return w(t, 0) + f(t);',A,0),
'out_vlatype':('int n = 2; typedef T A[n]; (void)sizeof(A); return w(t, 0) + f(t);',A,0),
'out_dlambda':('decltype([] { return 1; }) l; (void)l; return w(t, 0) + f(t);',L20,1),
'out_alias':('using X = decltype([] { return sizeof(T); }); X x; (void)x; return w(t, 0) + f(t);',L20,1),
'out_dtor':('struct L { T z; ~L() = default; }; (void)sizeof(L); return w(t, 0) + f(t);',A,1),
'in_vla':('int a[w(t, 0)]; return int(sizeof(a) / sizeof(int)) + f(t);',A,0),
'in_vlatype':('typedef T A[w(t, 0)]; return int(sizeof(A) / sizeof(T)) + f(t);',A,0),
'in_generic':('decltype([](auto x) { return w(x, 0); }) l; return l(t) + f(t);',L20,1),
'in_param':('decltype([](T x) { return w(x, 0); }) l; return l(t) + f(t);',L20,1),
'in_plain':('decltype([] { return w(T(), 0); }) l; return l() + f(t);',L20,1),
'in_size':('decltype([] { struct Q { char c[w(T(), 0)]; }; return Q(); }()) q{}; return int(sizeof(q)) + f(t);',L20,1),
'in_alias':('using X = decltype([] { return w(T(), 0); }); return X()() + f(t);',L20,1),
'in_targ':('return V<[] { return w(T(), 0); }()>::v + f(t);',L20,1),
'in_enum':('enum { v = [] { return w(T(), 0); }() }; return v + f(t);',L20,1),
'in_dtor':('struct L { int z = w(T(), 0); ~L() = default; }; return L().z + f(t);',L20,1),
'in_noexcept':('decltype([]() noexcept(w(T(), 0) == 7) {}) l; return (noexcept(l()) ? 7 : 50) + f(t);',L20,1),
}
H='template <class T> {k}int h(T t) {{ {b} }}'
def files(loc,b,wrong,ce):
    k='constexpr ' if ce else 'inline '; dep=DEP.format(w=WR if wrong else ''); fs={'dep/d.h':dep}; I='#include "dep/d.h"\n'
    h=H.format(k=k,b=b); M='int main() { return legacy::h(legacy::S()); }\n'
    T='#pragma once\n'+BASE+h+'\n}\n'
    one=lambda tail,h=h: {'src/m.cpp':I+BASE+h+'\n}\n'+tail}
    if loc=='same': return {**fs,**one(M)}
    if loc=='member': return {**fs,**one('int main() { return legacy::M<legacy::S>().h(legacy::S()); }\n','template <class T> struct M { '+k+'int h(T t) { '+b+' } };')}
    if loc=='static_member': return {**fs,**one('int main() { return legacy::M<legacy::S>::v; }\n',h+' template <class T> struct M { static int v; }; template <class T> int M<T>::v = h(T());')}
    if loc=='glambda': return {**fs,**one('int main() { return legacy::h(legacy::S()); }\n','inline constexpr auto h = [](auto t) { using T = decltype(t); '+b+' };')}
    if loc=='explicit_same': return {**fs,**one('template int legacy::h<legacy::S>(legacy::S);\n'+M)}
    if loc=='two_step': return {**fs,**one('int main() { return legacy::k<legacy::S>(); }\n',h+' template <class T> int k() { return h(T()); }')}
    if loc=='uneval': return {**fs,**one('int main() { return int(sizeof(legacy::h(legacy::S()))); }\n','template <class T> '+k+'auto h(T t) { struct R { char c[7]; }; struct R2 { char c[50]; }; if constexpr (w(T(), 0) == 7) { auto z = [&] { '+b+' }; (void)z; return R(); } else return R2(); }')}
    if loc=='uneval_auto': return {**fs,**one('int main() { return int(sizeof(legacy::h(legacy::S()))) == 4 ? 7 : 50; }\n','template <class T> '+k+'auto h(T t) { if constexpr (w(T(), 0) == 7) { '+b+' } else return \'a\'; }')}
    if loc=='uninst_member': return {**fs,**one('int main() { return legacy::M<legacy::S>::k(); }\n','template <class T> struct M { '+k+'int h(T t) { '+b+' } static int k() { return w(T(), 0); } };')}
    if loc=='never': return {**fs,**one('int main() { return legacy::w(legacy::S(), 0); }\n')}
    if loc=='friend': return {**fs,**one('int main() { return h(legacy::X<legacy::S>(), legacy::S()); }\n','template <class T> struct X { friend '+k+'int h(X, T t) { '+b+' } };')}
    if loc=='outside': return {**fs,**one('namespace app { using namespace legacy; '+h+' }\nint main() { return app::h(legacy::S()); }\n','')}
    if loc=='outside_using': return {**fs,**one('namespace app { using legacy::w; using legacy::f; using legacy::V; '+h+' }\nint main() { return app::h(legacy::S()); }\n','')}
    if ce and loc=='const': return {**fs,**one('constexpr int v = legacy::h(legacy::S());\nint main() { return v; }\n')}
    if ce and loc=='const_bound': return {**fs,**one('int main() { return int(sizeof(char[legacy::h(legacy::S())])); }\n')}
    if ce and loc=='const_targ': return {**fs,**one('int main() { return legacy::V<legacy::h(legacy::S())>::v; }\n')}
    if ce and loc=='const_if': return {**fs,**one('int main() { if constexpr (legacy::h(legacy::S()) == 7) return 7; else return 50; }\n')}
    if ce and loc=='const_case': return {**fs,**one('int main() { switch (7) { case legacy::h(legacy::S()): return 7; default: return 50; } }\n')}
    if ce and loc=='const_vartmpl': return {**fs,**one('int main() { return legacy::v<legacy::S>; }\n',h+' template <class T> constexpr int v = h(T());')}
    U='int use();\nint main() { return use(); }\n'; q='#include "../dep/d.h"\n'
    if loc=='other_file': return {**fs,'src/t.h':q+T,'src/m.cpp':'#include "t.h"\n'+U,'src/b.cpp':'#include "t.h"\nint use() { return legacy::h(legacy::S()); }\n'}
    if loc=='other_file_dep': # the header that takes the call over is read by the other file only
        fs['dep/d.h']=DEP.format(w=''); fs['dep/e.h']='#pragma once\nnamespace acme { '+(WR if wrong else '')+' }\n'
        return {**fs,'src/t.h':q+T,'src/m.cpp':'#include "t.h"\n'+U,'src/b.cpp':'#include "t.h"\n#include "../dep/e.h"\nint use() { return legacy::h(legacy::S()); }\n'}
    if loc=='extern_template': return {**fs,'src/t.h':q+T,'src/m.cpp':'#include "t.h"\nextern template int legacy::h<legacy::S>(legacy::S);\n'+M,'src/b.cpp':'#include "t.h"\ntemplate int legacy::h<legacy::S>(legacy::S);\n'}
    if loc=='declared_only': return {**fs,'src/t.h':q+T.replace(h,h+' int use(S s);'),'src/m.cpp':'#include "t.h"\nint main() { return legacy::use(legacy::S()); }\n','src/b.cpp':'#include "t.h"\nint legacy::use(S s) { return h(s); }\n'}
    if loc=='export': # defined and explicitly instantiated in one file, only declared where it is called
        return {**fs,'src/m.cpp':'namespace legacy { struct S {}; template <class T> int h(T t); }\nint main() { return legacy::h(legacy::S()); }\n','src/b.cpp':I+BASE+H.format(k='',b=b)+'\n}\ntemplate int legacy::h<legacy::S>(legacy::S);\n'}
    if loc=='two_types': return {**fs,'src/t.h':q+T,'src/m.cpp':'#include "t.h"\nint use();\nint main() { return legacy::h(legacy::S()) == 7 ? use() : 50; }\n','src/b.cpp':'#include "t.h"\nnamespace legacy { struct Z {}; constexpr int f(Z) { return 0; } }\nint use() { return legacy::h(legacy::Z()); }\n'}
LOC='same member static_member glambda explicit_same two_step uneval uneval_auto uninst_member never friend outside outside_using const const_bound const_targ const_if const_case const_vartmpl other_file other_file_dep extern_template declared_only export two_types'.split()
J=[]
for loc in LOC:
    for n,(b,stds,ce) in B.items():
        for wrong in (1,0):
            fs=files(loc,b,wrong,ce)
            if fs:
                for std in stds.split():
                    if std in os.environ.get('STDS',std).split(): J.append((f'{loc}|{n}|{"wrong" if wrong else "right"}',std,fs))
def one(j,W,SLIP,extra=()):
    r=one_(j,W,SLIP,extra); (n,std,fs),mode=j; shutil.rmtree(W/(''.join(c if c.isalnum() else '_' for c in n+std)+mode)/'st',ignore_errors=True); return r
def one_(j,W,SLIP,extra=()):
    (n,std,fs),mode=j; d=W/(''.join(c if c.isalnum() else '_' for c in n+std)+mode); shutil.rmtree(d,ignore_errors=True)
    for f,t in fs.items(): (d/f).parent.mkdir(parents=True,exist_ok=True); (d/f).write_text(t)
    s=d/'src'; fl=['-std='+std,'-w','-I'+str(d)]; r=dict(name=n,std=std,mode=mode); us=sorted(s.glob('*.cpp'))
    def val(o,*x):
        q=sh(CC,*fl,*x,*us,'-o',d/o)
        return sh(d/o).returncode if not q.returncode else 'NOCOMPILE '+next((l for l in q.stderr.splitlines() if 'error' in l or 'undefined' in l),'')[-140:]
    r['pre']=val('a')
    if r['pre']!=7: r['st']='bad'; return r
    (d/'cdb.json').write_text(json.dumps([dict(directory=str(s),file=str(u),arguments=[CC,*fl,'-c',str(u)]) for u in us]))
    q=sh(SLIP,'migrate','run','--from','legacy','--to','acme','-j','1',*(['--site-ladders','--judge-rounds','20'] if mode=='lad' else ['--judged-control','--judge-rounds','40'] if mode=='jud' else []),*extra,*(['--policy',d/'policy'] if (d/'policy').exists() else []),'--db',d/'cdb.json','--owned',s,'--store',d/'st','--patch',d/'p','--summary',d/'s.json','--declared',d/'d.decl','--relative-to',s,'--vfs',d/'v.json')
    S=json.loads((d/'s.json').read_text()) if (d/'s.json').exists() else {}
    if not S: r['st']='run '+q.stderr[-300:]; return r
    g=next((x['publication'] for x in reversed(S.get('rounds') or []) if x.get('publication')),{})
    f=lambda k: [(pathlib.Path(x['main']).name,x.get('reasons'),x.get('findings'),x.get('causes')) for x in g.get(k) or [] if isinstance(x,dict)]
    r['nv']=f('published_not_verified'); r['rej']=[f('rejected') for _ in (0,)][0]; r['said']=[l for l in q.stdout.splitlines()+q.stderr.splitlines() if 'not verified' in l]
    if not (d/'p').exists() or not (d/'p').read_text().strip(): r['st']='nothing'; return r
    r['files']=sorted(l.split('/')[-1].replace('+++ ','') for l in (d/'p').read_text().splitlines() if l.startswith('+++ ')); r['post']=val('b','-ivfsoverlay',d/'v.json'); r['st']='same' if r['post']==r['pre'] else 'WRONG'
    return r
def main(J,argv):
    import collections
    label,slip,n=argv[1:4]; modes=(argv[4] if len(argv)>4 else 'ord').split(','); part=argv[5] if len(argv)>5 else ''; extra=argv[6:]
    W=pathlib.Path('$BUILD/617-scratch/hard')/label; k=collections.Counter()
    with ThreadPoolExecutor(int(n)) as ex, open(f'$BUILD/617-scratch/hard-{label}.jsonl','w') as o:
        for r in ex.map(lambda j: one(j,W,slip,extra),[(j,m) for j in J if part in j[0] for m in modes]): o.write(json.dumps(r)+'\n'); o.flush(); k[(r['name'].split('|')[-1],r['std'],r['mode'],r['st'][:30])]+=1
    for x,v in sorted(k.items()): print(*x,v)
if __name__=='__main__': main(J,sys.argv)
