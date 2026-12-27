"""g.py hand | run <bin> <label> [mode] ; NAMES=, STDS= : read-only templates that GAIN what moves (sites that stay)"""
import sys,os,json,subprocess as sp,shutil,re
from concurrent.futures import ThreadPoolExecutor
R='$BUILD/hdr-scratch/g730/w'
env={k:v for k,v in os.environ.items() if k not in('MAKEFLAGS','CARGO_MAKEFLAGS','SLIP_JOBSERVER_FIFO','JOBSERVER_FIFO')}; env['SLIP_HARNESS']='1'
H='#pragma once\n'
OTHER='namespace other { struct W { int w = 1; }; }\n'
def prog(own,tmpl,main,other=OTHER,ns='acme',more={},std='17',tmplns=None):
    # own.h: the owned operator is declared before the read-only template
    t=(f'namespace {ns} {{\n{tmpl}}}\n' if ns else tmpl)
    return dict(files={'dep/other.h':H+other,'dep/t.h':H+'#include "other.h"\n'+t,
      'own.h':H+'#include "dep/other.h"\n'+own+'#include "dep/t.h"\n','m.cpp':'#include "own.h"\n'+main,**more},std=std)
P={}
# the three places of the real run: comparison operators of the owned types arrive in the lookup of a read-only template
OPS=lambda op: f'namespace legacy {{\nstruct K {{ int k = 0; }};\ninline bool operator{op}(K a, K b) {{ return a.k {op} b.k; }}\ntemplate <class T> struct V {{ T t; }};\ntemplate <class T> bool operator{op}(V<T> a, V<T> b) {{ return a.t {op} b.t; }}\n}}\n'
for n,op in (('eq','=='),('lt','<'),('gt','>')):
    T=f'template <class T> struct Pair {{ T a; int b; bool test(const Pair &r) const {{ return a {op} r.a; }} }};\ntemplate <class T> struct Info {{ static bool is(const T &l, const T &r) {{ return l {op} r; }} }};\n'
    P['right-'+n]=prog(OPS(op),T,f'int main() {{ acme::Pair<int> p{{1, 0}}, q{{2, 0}}; legacy::K k; k.k = 3; return 10 + p.test(q) + 2 * acme::Info<int>::is(4, 3) + k.k + 4 * acme::Info<legacy::K>::is(k, k); }}\n')
    P['right-none-'+n]=prog(OPS(op),T,'int main() { legacy::K k; k.k = 7; return k.k; }\n')
    # the moved operator converts from int
    P['right-conv-'+n]=prog(f'namespace legacy {{ struct K {{ int k; K(int i) : k(i) {{}} }}; inline bool operator{op}(K, K) {{ return true; }} }}\n',T,'int main() { return 10 + acme::Info<int>::is(4, 4) + 2 * acme::Info<int>::is(3, 4); }\n')
EL='namespace legacy { inline int operator%(other::W, int) { return 11; } }\n'
FIVE='template <class T> int operator%(T, int) { return 5; }\n'
NARROW='template <class T> char operator%(T, int) noexcept { return 5; }\n'
C={ # form: (own, template text, call, std)
'plain':(EL,FIVE+'template <class T> int pick(T t) { return t % 1; }\n','acme::pick(other::W())','17'),
'member':(EL,FIVE+'template <class T> struct S { T t; int pick() const { return t % 1; } };\n','acme::S<other::W>().pick()','17'),
'init':(EL,FIVE+'template <class T> struct S { int v = T() % 1; };\n','acme::S<other::W>().v','17'),
'static':(EL,FIVE+'template <class T> struct S { static int v; };\ntemplate <class T> int S<T>::v = T() % 1;\n','acme::S<other::W>::v','17'),
'var':(EL,FIVE+'template <class T> int v = T() % 1;\n','acme::v<other::W>','17'),
'deflt':(EL,FIVE+'template <class T> int pick(T t, int v = T() % 1) { return v; }\n','acme::pick(other::W())','17'),
'lambda':(EL,FIVE+'template <class T> int pick(T t) { return [&] { return t % 1; }(); }\n','acme::pick(other::W())','17'),
'glambda':(EL,FIVE+'template <class T> int pick(T t) { return [](auto x) { return x % 1; }(t); }\n','acme::pick(other::W())','17'),
'nested':(EL,FIVE+'template <class T> struct S { template <class U> static int in(U u) { return u % 1; } };\n','acme::S<int>::in(other::W())','17'),
'overload':(EL,'template <class T> auto pick(T t, int) -> decltype(t % 1, 11) { return 11; }\ntemplate <class T> int pick(T, long) { return 5; }\n','acme::pick(other::W(), 0)','17'),
'spec':(EL,'template <class T, class = void> struct has { static constexpr int v = 5; };\ntemplate <class T> struct has<T, decltype(void(T() % 1))> { static constexpr int v = 11; };\n','acme::has<other::W>::v','17'),
'deftarg':(EL,'template <class T, class U = decltype(T() % 1)> int pick(T) { return 11; }\ntemplate <class T, class... X> int pick(T, X...) { return 5; }\n','acme::pick(other::W())','17'),
'concept':(EL,'template <class T> concept Mod = requires(T t) { t % 1; };\ntemplate <class T> int pick(T) { if constexpr (Mod<T>) return 11; else return 5; }\n','acme::pick(other::W())','20'),
'constr':(EL,'template <class T> int pick(T) requires requires(T t) { t % 1; } { return 11; }\ntemplate <class T> int pick(T) { return 5; }\n','acme::pick(other::W())','20'),
'requires':(EL,'template <class T> int pick(T) { return requires(T t) { t % 1; } ? 11 : 5; }\n','acme::pick(other::W())','20'),
'noexc':(EL,NARROW+'template <class T> int pick(T t) { return noexcept(t % 1) ? 5 : 11; }\n','acme::pick(other::W())','17'),
'noexspec':(EL,NARROW+'template <class T> void run(T t) noexcept(noexcept(t % 1)) {}\n','(noexcept(acme::run(other::W())) ? 5 : 11)','17'),
'expl':(EL,NARROW+'template <class T> struct S { explicit(sizeof(T() % 1) == 1) S(T) {} };\ntemplate <class T> int pick(T t) { return __is_convertible(T, S<T>) ? 11 : 5; }\n','acme::pick(other::W())','20'),
'sizeof':(EL,NARROW+'template <class T> int pick(T t) { return sizeof(t % 1) == 4 ? 11 : 5; }\n','acme::pick(other::W())','17'),
'decl':(EL,NARROW+'template <class T> int pick(T t) { decltype(t % 1) r = decltype(t % 1)(300); return r == 300 ? 11 : 5; }\n','acme::pick(other::W())','17'),
'auto':(EL,NARROW+'template <class T> auto pick(T t) { return t % 1; }\n','(sizeof(acme::pick(other::W())) == 4 ? 11 : 5)','17'),
'trail':(EL,NARROW+'template <class T> auto pick(T t) -> decltype(t % 1) { return 5; }\n','(sizeof(acme::pick(other::W())) == 4 ? 11 : 5)','17'),
'nttp':(EL,NARROW+'template <int N> struct I { static constexpr int v = N; };\ntemplate <class T> int pick(T t) { return I<sizeof(t % 1)>::v; }\n','acme::pick(other::W())','17'),
'array':(EL,NARROW+'template <class T> struct S { char c[sizeof(T() % 1)]; };\n','sizeof(acme::S<other::W>)','17'),
'enumv':(EL,NARROW+'template <class T> struct S { enum { v = sizeof(T() % 1) }; };\n','acme::S<other::W>::v','17'),
'alias':(EL,NARROW+'template <class T> using R = decltype(T() % 1);\n','sizeof(acme::R<other::W>)','17'),
'bitf':(EL,NARROW+'template <class T> struct S { int b : sizeof(T() % 1) * 4; };\ntemplate <class T> int pick(T) { S<T> s; s.b = 1000; return s.b == 1000 ? 11 : 5; }\n','acme::pick(other::W())','17'),
'if':(EL,NARROW+'template <class T> int pick(T t) { if constexpr (sizeof(t % 1) == 4) return 11; else return 5; }\n','acme::pick(other::W())','17'),
'conv':('namespace legacy { struct M { int m; M(int i) : m(i) {} }; inline int size(M) { return 11; } }\n','int size(...) { return 5; }\ntemplate <class T> int pick(T t) { return size(t); }\n'.replace('int size','inline int size'),'acme::pick(1)','17'),
'convop':('namespace legacy { struct M { int m; M(other::W) : m(1) {} }; inline int operator%(M, int) { return 11; } }\n','inline int operator%(other::W, long) { return 5; }\ntemplate <class T> int pick(T t) { return t % 1; }\n','acme::pick(other::W())','17'),
'convsfinae':('namespace legacy { struct M { int m; M(int i) : m(i) {} }; inline int size(M) { return 11; } }\n','inline void size(void *, int) {}\ntemplate <class T> auto pick(T t, int) -> decltype(size(t), 11) { return 11; }\ntemplate <class T> int pick(T, long) { return 5; }\n','acme::pick(1, 0)','17'),
'func':('namespace legacy { inline int size(int) { return 11; } }\n','inline int size(long) { return 5; }\ntemplate <class T> int pick(T t) { return size(t); }\n','acme::pick(1)','17'),
'addr':('namespace legacy { inline int size(int) { return 11; } }\n','inline int size(long) { return 5; }\ninline int call(int (*f)(int), long) { return 11; }\ninline int call(int (*f)(long), ...) { return 5; }\ntemplate <class T> int pick(T t) { return call(&size, t); }\n','acme::pick(1L)','17'),
'range':('namespace legacy { inline bool operator!=(other::It a, other::It b) { return false; } }\n','template <class T> int pick(T t) { int n = 5; for (int x : t) n = 11; return n; }\n','acme::pick(other::L())','17'),
}
IT='namespace other { struct It { const int *p; int operator*() const { return *p; } It &operator++() { ++p; return *this; } }; struct L { int d[1] = {1}; It begin() const { return {d}; } It end() const { return {d + 1}; } }; template <class T> bool operator!=(T a, It b) { return a.p != b.p; } }\n'
for n,(own,t,call,std) in C.items():
    o=IT if n=='range' else OTHER
    P['wrong-'+n]=prog(own,t,f'int main() {{ return {call}; }}\n',other=o,std=std)
    # nothing instantiates the changed name with a type the mover takes
    inert=call.replace('other::W','other::Q')
    if inert!=call: P['inert-'+n]=prog(own,t,f'int main() {{ return {inert}; }}\n',other=o+'namespace other { struct Q { int q = 1; }; struct V { int v; }; inline int operator%(Q, int) { return 7; } }\n',std=std)
# two readers: one has the instantiation, one the definition alone
own,t,call,_=C['plain']
P['wrong-second']=prog(own,t,'int other_unit();\nint main() { return other_unit(); }\n',more={'b.cpp':f'#include "own.h"\nint other_unit() {{ return {call}; }}\n'})
P['wrong-explicit']=prog(own,t.replace('int pick','int pick')+'','template int acme::pick<other::W>(other::W);\nint f(other::W);\nint main() { return acme::pick(other::W()); }\n')
P['wrong-extern']=prog(own,t,'extern template int acme::pick<other::W>(other::W);\nint main() { return acme::pick(other::W()); }\n',more={'b.cpp':'#include "own.h"\ntemplate int acme::pick<other::W>(other::W);\n'})
# the instantiating unit does not see the owned operator: nothing changes there (an ODR pair)
P['wrong-ownedcaller']=prog(own,t,f'namespace legacy {{ inline int go() {{ return {call}; }} }}\nint main() {{ return legacy::go(); }}\n')
# gained, and NOT a mover: a rewritten using-directive shows a stayer what the destination had before
UD='namespace acme { inline int operator%(other::W, int) { return 11; } }\n'
GT='template <class T> int operator%(T, int) { return 5; }\ntemplate <class T> int pick(T t) { return t % 1; }\n'
FT='template <class T> int pick(T t) { return t % 1; }\n'
FO='namespace other { template <class T> int operator%(W, T) { return 5; } }\n'
GO='namespace legacy { struct K { int k = 7; }; }\nusing namespace legacy;\n'
P['wrong-exist-dir']=prog(GO,GT,'int main() { return pick(other::W()) + K().k; }\n',other=OTHER+UD,ns='')
P['right-exist-dir']=prog(GO,GT,'int main() { return pick(1.5f == 1 ? other::V() : other::V()) + K().k; }\n',other=OTHER+'namespace other { struct V { int v; }; }\n'+UD,ns='')
P['right-exist-none']=prog(GO,GT,'int main() { return K().k; }\n',other=OTHER+UD,ns='')
P['wrong-exist-dir2']=prog('namespace legacy { struct K { int k = 7; }; }\nnamespace far { using namespace legacy; }\n',FT,'int main() { return far::pick(other::W()) + legacy::K().k; }\n',other=OTHER+FO+UD,ns='far')
P['wrong-mover-dir']=prog('namespace legacy { inline int operator%(other::W, int) { return 11; } }\nnamespace far { using namespace acme; }\n',FT,'int main() { return far::pick(other::W()); }\n',other=OTHER+FO+'namespace acme { struct D { }; }\n',ns='far')
# class 3 gained: the mover hid a member of the source namespace that stays; the template of the same inner namespace finds that one instead
DEPL='inline int operator%(other::W, long) { return 5; }\n'
SUB=lambda own,t,main,**k: prog(own,'namespace legacy { '+DEPL+'namespace sub {\n'+t+'} }\nnamespace dsub = legacy::sub;\n',main,ns='',**k)
EH='namespace legacy { namespace sub { inline int operator%(other::W, int) { return 11; } } }\n'
PK='template <class T> int pick(T t) { return t % 1; }\n'
P['wrong-hid']=SUB(EH,PK,'int main() { return dsub::pick(other::W()); }\n')
P['wrong-hid-sfinae']=SUB(EH.replace('return 11','return 1').replace('inline int operator%(other::W, int)','inline char operator%(other::W, int)'),'template <class T> int pick(T t) { return sizeof(t % 1) == 1 ? 11 : 5; }\n','int main() { return dsub::pick(other::W()); }\n')
P['right-hid']=SUB(EH.replace('other::W','Z').replace('sub { ','sub { struct Z {}; '),PK,'int main() { return dsub::pick(other::Q()); }\n',other=OTHER+'namespace other { struct Q {}; inline int operator%(Q, int) { return 7; } }\n')
P['right-hid-int']=SUB(EH.replace('other::W','Z').replace('sub { ','sub { struct Z {}; '),PK,'int main() { return 8 + dsub::pick(3); }\n')
P['right-hid-none']=SUB(EH,PK,'int main() { return 7; }\n')
# class 3 in every form: the mover is in legacy::sub and hid the operator of legacy, which stays
MASK='namespace legacy { namespace sub { struct No {}; inline int operator%(No, int) { return 0; } } }\n'
for n,(own,t,call,std) in list(C.items()):
    if own!=EL: continue
    pre=next((x for x in (FIVE,NARROW) if t.startswith(x)),None)
    body=t[len(pre):] if pre else t
    o=own.replace('{ inline','{ namespace sub { inline')[:-1]+' }\n' if pre else MASK
    P['wrong-h3-'+n]=prog(o,'namespace legacy {\n'+(pre or DEPL.replace('long','int').replace('5','11'))+'namespace sub {\n'+body+'} }\nnamespace dep = legacy::sub;\n',f"int main() {{ return {call.replace('acme::','dep::')}; }}\n",ns='',std=std)
# a gained overload that a lambda's noexcept shows (owned template)
F12='namespace other { template <class T> constexpr char operator%(W, T) noexcept { return 5; } } namespace acme { constexpr int operator%(other::W, int) { return 11; } }\n'
def owned(t,call,other): return dict(files={'dep/op.h':H+OTHER+other,'own.h':H+'#include "dep/op.h"\nnamespace legacy {\n'+t+'}\n','m.cpp':'#include "own.h"\n'+f'namespace legacy {{ int run() {{ return {call}; }} }}\nint main() {{ return legacy::run(); }}\n'},std='17')
P['wrong-f12']=owned('template <class T> int pick(T t) { auto l = [](auto x) noexcept(noexcept(x % 1)) { return 0; }; return noexcept(l(t)) ? 5 : 11; }\n','pick(other::W())',F12)
IT4='namespace other { struct Tag {}; template <class T> struct R { int a[3] = {1,2,4}; }; template <class R_> const int *begin(const R_ &r) { return r.a + 1; } template <class R_> const int *end(const R_ &r) { return r.a + 3; } } namespace acme { template <class T> const int *begin(const other::R<T> &r) { return r.a; } }\n'
P['wrong-f4-begin']=owned('struct Tag2 {};\ntemplate <class T> int pick(const T &r) { int s = 0; for (int v : r) s += v; return s; }\n','pick(other::R<Tag2>())',IT4)
# every wrong twin without its instantiation: only the definition is left
for n in [n for n in P if n.startswith('wrong-')]:
    p=P[n]; f={k:v for k,v in p['files'].items() if k!='b.cpp'}; f['m.cpp']='#include "own.h"\nint main() { return 7; }\n'
    if n=='wrong-ownedcaller': continue
    P['right-defonly-'+n[6:]]=dict(files=f,std=p['std'])
# loss direction of the specialization and of the plain form: the read-only template is in the source namespace
for n in ('spec','plain'):
    own,t,call,std=C[n]; nm='dhas' if n=='spec' else 'dpick'
    P['wrong-loss-'+n]=prog(own,'namespace legacy {\n'+t+'}\nnamespace dep = legacy;\n',f"int main() {{ return {call.replace('acme::','dep::')}; }}\n",ns='',std=std)
def write(d,F,moved=False):
    shutil.rmtree(d,ignore_errors=True)
    for p,t in F.items():
        os.makedirs(os.path.dirname(f'{d}/{p}'),exist_ok=True)
        open(f'{d}/{p}','w').write(t.replace('legacy','acme') if moved and not p.startswith('dep/') else t)
def vals(d,F,std):
    o=[]; src=[f'{d}/{p}' for p in F if p.endswith('.cpp')]
    for k in ('clang++-19','g++-13'):
        e=f'{d}/{k}.exe'; r=sp.run([k,'-std=c++'+std,'-O1','-w','-I'+d,*src,'-o',e],capture_output=True,text=True)
        o.append('NB:'+(re.findall('error: .*',r.stderr) or ['?'])[0][7:60] if r.returncode else sp.run([e]).returncode)
    return o
MODE={'eng':['--judged-control','--judge-rounds','40'],'lad':['--site-ladders'],'ord':['--judge-rounds','3'],'open':['--judged-control','--judge-rounds','40','--open-world']}
if os.environ.get('CW'): MODE={k:[x for x in v if x!='--open-world']+(['--closed-world'] if k!='open' else []) for k,v in MODE.items()}
def go(j):
    kind,n,std=j[:3]; F=P[n]['files']
    if kind=='hand':
        d=f'{R}/hand/{n}-{std}'; write(d+'/a',F); write(d+'/b',F,True); a,b=vals(d+'/a',F,std),vals(d+'/b',F,std)
        bad=(a!=b)!=n.startswith('wrong') or any(isinstance(x,str) for x in a)
        return f'{n} {std} {a} -> {b}'+('   ??? NOT AS NAMED' if bad else '')
    b,label,mode=j[3:]; d=f'{R}/{label}-{mode}/{n}-{std}'; shutil.rmtree(d,ignore_errors=True); s=d+'/s'; write(s,F)
    src=[p for p in F if p.endswith('.cpp')]
    json.dump([dict(directory=s,file=f'{s}/{p}',arguments=['clang++-19','-std=c++'+std,'-I'+s,'-c',f'{s}/{p}']) for p in src],open(d+'/cdb.json','w'))
    x=sp.run(['nice',b,'migrate','run','--from','legacy','--to','acme','-j','2','--db',d+'/cdb.json','--owned',s,'--readonly',s+'/dep','--store',d+'/st','--summary',d+'/q','--relative-to',s,'--patch',d+'/p',*MODE[mode]],cwd=d,env=env,capture_output=True,text=True); open(d+'/out','w').write(x.stdout+x.stderr)
    try: q=json.load(open(d+'/q'))
    except Exception: return f'{label} {mode} {n} {std} NOSUM {x.stderr[-200:]}'
    c=q.get('stayer_census') or {}; a=vals(s,F,std); g=None
    if os.path.exists(d+'/p') and os.path.getsize(d+'/p'):
        shutil.copytree(s,d+'/g'); sp.run(['patch','-p0','-s'],cwd=d+'/g',stdin=open(d+'/p')); g=vals(d+'/g',F,std)
    return f'{label} {mode} {n} {std} {q["stop_reason"]} move {c.get("movers")} stay {c.get("stayers")} {[z["name"] for z in c.get("rows",[])]} rounds {q.get("judge_rounds")} {a} -> {g}'+('   <<<<<<<< WRONG IMAGE' if g is not None and g!=a else '')
if __name__=='__main__':
    names=[n for n in P if not os.environ.get('NAMES') or re.search(os.environ['NAMES'],n)]
    stds=os.environ.get('STDS','17,20,23').split(',')
    J=[(sys.argv[1],n,s,*sys.argv[2:4],*(sys.argv[4:5] or ['eng'])) for n in names for s in stds if s>=P[n]['std']]
    with ThreadPoolExecutor(8) as ex:
        for o in ex.map(go,J): print(o,flush=True)
