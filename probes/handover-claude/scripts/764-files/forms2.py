# forms.py <slip> <out> [modes] [stds] [regex]: `has` stays (policy), `kas` moves, both write the form; kas has a local static and is used in two units
import json,os,re,shutil,subprocess,sys
SLIP,W=sys.argv[1],sys.argv[2]; MD=(sys.argv[3] if len(sys.argv)>3 else 'ordinary').split(','); ST=(sys.argv[4] if len(sys.argv)>4 else '20').split(','); RX=sys.argv[5] if len(sys.argv)>5 else '.'
CC=['clang++-19','clang++-22','g++-13','g++-14']
M={'ordinary':[],'ladders':['--site-ladders','--judge-rounds','20'],'engine':['--judged-control','--judge-rounds','40']}
ENV={k:v for k,v in os.environ.items() if k not in('MAKEFLAGS','CARGO_MAKEFLAGS','JOBSERVER_FIFO','SLIP_JOBSERVER_FIFO')}; ENV['SLIP_HARNESS']='1'
I='''#pragma once
#include <type_traits>
namespace legacy { namespace md {
namespace detail {
template <class V> struct Info { static const int value = 4; using type = int; static int fn(V); template <class W> struct in { static const int value = 4; }; };
%s
}
inline int apart() { return 8; }
} }
'''
H={'var':'template <class V> constexpr int var = 4;','tfun':'template <class V> int tfun(V);','ofun':'int ofun(int); int ofun(char);','one':'int one(int);','Al':'template <class V> using Al = Info<V>;','En':'template <class V> using En = std::enable_if_t<Info<V>::value == 4, int>;','Box':'template <int N> struct Box {};','C':'template <class V> concept C = Info<V>::value == 4;'}
C20='template <class V> concept C = Info<V>::value == 4;'
E='std::enable_if_t<%s, int>'
def fn(ret,par='int m',head='class X',tail='',call='@<int>(#)'): return ('template <%s> inline %s @(%s)%s { BODY }'%(head,ret,par,tail),call)
F={
 'enable_if value':fn(E%'detail::Info<X>::value == 4'),
 'member template value':fn(E%'detail::Info<X>::template in<int>::value == 4'),
 'alias to the class':fn(E%'detail::Al<X>::value == 4'),
 'alias template around it':fn('detail::En<X>'),
 'variable template':fn(E%'detail::var<X> == 4'),
 'sizeof an expression':fn(E%'sizeof(detail::Info<X>::value) == 4'),
 'noexcept as an operand':fn(E%'!noexcept(detail::Info<X>::fn(X()))'),
 'decltype, static member':fn('decltype(detail::Info<X>::fn(X()))'),
 'decltype, template call':fn('decltype(detail::tfun(X()))'),
 'decltype, explicit template call':fn('decltype(detail::tfun<X>(X()))'),
 'decltype, overloaded call':fn('decltype(detail::ofun(X()))'),
 'decltype, one function':fn('decltype(detail::one(X()))'),
 'decltype, trailing':fn('auto',tail=' -> decltype(detail::Info<X>::fn(X()))'),
 'array bound':fn('int','int m, int (*p)[detail::Info<X>::value] = nullptr'),
 'template parameter type':fn('int',head='class X, '+E%'detail::Info<X>::value == 4'+' = 0'),
 'class template argument':fn('int','int m, detail::Box<detail::Info<X>::value> * = nullptr'),
 'noexcept of the function':fn('int',tail=' noexcept(detail::Info<X>::value == 4)'),
 'noexcept in a parameter':fn('int','int m, void (*p)(X) noexcept(detail::Info<X>::value == 4) = nullptr'),
 'default template argument':fn('int',head='class X, class = '+E%'detail::Info<X>::value == 4'),
 'class type parameter':fn('int','int m, detail::Info<X> * = nullptr'),
 'typename member':fn('typename detail::Info<X>::type'),
 'body':('template <class X> inline int @(int m) { (void)detail::Info<X>::value; BODY }','@<int>(#)'),
 'inline variable template':('template <class X> inline '+E%'detail::Info<X>::value == 4'+' @ = 0;','(@<int> += #)'),
 'static member of a class template':('template <class X, '+E%'detail::Info<X>::value == 4'+' = 0> struct S@ { static inline int n = 0; };','(S@<int>::n += #)'),
 'member function template':('struct S@ { template <class X> static '+E%'detail::Info<X>::value == 4'+' f(int m) { BODY } };','S@::f<int>(#)'),
}
ET=E%'detail::Info<X>::value == 4'
TYP={ # the respelled stayer writes the type elsewhere, kas in its signature
 'type in a body':'template <class X> inline int has(int m) { using R = '+ET+'; return R(1) + m; }',
 'type in an alias template':'template <class X> using Has = '+ET+';\ntemplate <class X> inline Has<X> has(int m) { return 1 + m; }',
 'type of a data member':'template <class X> struct Has { '+ET+' n = 1; };\ntemplate <class X> inline int has(int m) { return Has<X>().n + m; }',
 'type of a variable template':'template <class X> inline '+ET+' has_v = 1;\ntemplate <class X> inline int has(int m) { return has_v<X> + m; }',
 'type in a member function':'template <class X> struct Has { '+ET+' f() { return 1; } };\ntemplate <class X> inline int has(int m) { return Has<X>().f() + m; }',
 'type in a base':'template <class T> struct Id { int n = 1; };\ntemplate <class X> struct Has : Id<'+ET+'> {};\ntemplate <class X> inline int has(int m) { return Has<X>().n + m; }',
 'expression in a body only':'template <class X> inline int has(int m) { return (detail::Info<X>::value == 4) + m; }',
}
for k in TYP: F[k]=F['enable_if value']
F20={
 'requires clause, value':('template <class X> requires (detail::Info<X>::value == 4) inline int @(int m) { BODY }','@<int>(#)'),
 'requires clause, concept':('template <class X> requires detail::C<X> inline int @(int m) { BODY }','@<int>(#)'),
 'trailing requires':fn('int',tail=' requires (detail::Info<X>::value == 4)'),
 'constrained parameter':fn('int',head='detail::C X'),
 'constrained auto':('inline int @(detail::C auto m) { BODY }','@(#)'),
 'concept as an operand':fn(E%'detail::C<X>'),
 'requires expression, type':fn(E%'requires { typename detail::Info<X>::type; }'),
 'requires expression, value':fn(E%'requires { detail::Info<X>::value; }'),
 'lambda in decltype':fn('int','int m, decltype([] { return detail::Info<X>::value; }) * = nullptr'),
 'lambda in a template argument':fn(E%'([] { return detail::Info<X>::value; }()) == 4'),
}
def call(*a,**k): return subprocess.run(a,capture_output=True,text=True,**k)
def values(d,std):
    o=[]
    for c in CC:
        r=call(c,'-std=c++'+std,'-w','-I'+d,d+'/b.cpp',d+'/m.cpp','-o',d+'/exe')
        o.append(str(call(d+'/exe').returncode) if r.returncode==0 else 'nolink' if 'undefined reference' in r.stderr else 'nocompile')
    return o
def syms(d,std,c):
    o=[]
    for u in 'mb':
        r=call(c,'-std=c++'+std,'-w','-I'+d,'-c',f'{d}/{u}.cpp','-o',f'{d}/{u}.o')
        if r.returncode: o.append(['nocompile']); continue
        o.append(sorted({l.split()[-1] for l in call('nm',f'{d}/{u}.o').stdout.splitlines() if 'kas' in l and 'ZGV' not in l and '_ZZ' not in l}))
    return o
if __name__=='__main__':
  for std in ST:
    for n,(t,c) in {**F,**(F20 if std!='17' else {})}.items():
      if not re.search(RX,n): continue
      # the template has to be a unit of its own name: a struct form is held by the struct's name
      hold='Shas' if 'S@' in t else 'has'
      g=lambda nm,b: t.replace('BODY',b).replace('@',nm)
      cl=lambda nm,v: re.sub(r'(S?%s)'%nm,r'legacy::md::\1',c.replace('@',nm).replace('#',str(v)))
      k='static int n = 0; return n += m;'
      if 'BODY' not in t: pass
      src={'i.h':I%'\n'.join(v for k,v in H.items() if re.search(r'detail::%s\b'%k,t)),
           'has.h':'#pragma once\n#include "i.h"\nnamespace legacy { namespace md {\n'+(TYP.get(n) or g('has','return 1 + m;'))+'\n} }\n',
           'k.h':'#pragma once\n#include "i.h"\nnamespace legacy { namespace md {\n'+g('kas',k)+'\n} }\nint other();\n',
           'b.cpp':'#include "k.h"\nint other() { return '+cl('kas',5)+'; }\n',
           'm.cpp':'#include "has.h"\n#include "k.h"\nint main() { other(); return '+cl('has',3)+' + '+cl('kas',2)+' + legacy::md::apart(); }\n'}
      if os.environ.get('EXTERN'):
        if n in ('inline variable template','static member of a class template','constrained auto','member function template'): continue
        sig=re.match(r'template <(?:[^<>]|<[^<>]*(?:<[^<>]*>[^<>]*)*>)*> *',g('kas','')).group()
        full=g('kas','return 100 + m;'); decl=re.sub(r' *\{ return 100 \+ m; \}$',';',full).replace(' inline','').replace('(void)detail::Info<X>::value;','')
        if n=='body': decl='template <class X> int kas(int m);'
        x=decl[len(sig):]; x=re.sub(r'^requires (\([^)]*\)|detail::C<X>) *','',x); x=re.sub(r' requires .*;$',';',x)
        x=re.sub(r' = nullptr','',x).replace('kas(','kas<int>(').replace('<X>','<int>').replace('X()','int()').replace('(X)','(int)')
        src['k.h']=src['k.h'].split('template')[0]+decl+'\nextern template '+x+'\n} }\n'
        src['b.cpp']='#include "k.h"\nnamespace legacy { namespace md {\n'+re.sub(r' = (0|nullptr|std::enable_if_t<detail::Info<X>::value == 4, int>)(?=[>)])','',full.replace(' inline',''))+'\ntemplate '+x+'\n} }\n'
        src['m.cpp']=src['m.cpp'].replace('other(); ','')
      if os.environ.get('MACRO'):
        src['i.h']=src['i.h'].replace('namespace legacy {','#include "dep/dep.h"\nnamespace legacy {',1); src['has.h']=src['has.h'].replace('return 1 + m','return THING()().n + m')
      for m in MD:
        r=f"{W}/{re.sub(r'[^a-z0-9]+','-',n)}-{std}-{m}"; shutil.rmtree(r,ignore_errors=True); s=r+'/src'; os.makedirs(s)
        for f,x in src.items(): open(f'{s}/{f}','w').write(x)
        json.dump([{'directory':s,'file':f'{s}/{u}.cpp','arguments':['clang++-19','-std=c++'+std,'-I'+s,'-c',f'{s}/{u}.cpp']} for u in 'bm'],open(r+'/db.json','w'))
        open(r+'/policy','w').write('' if os.environ.get('MACRO') else ''.join(f'stay legacy::md::{h}\n' for h in ('has','Has','has_v','Id') if re.search(r'\b%s\b'%h,src['has.h'])) if n in TYP else f'stay legacy::md::{hold}\n'); os.makedirs(s+'/dep'); open(s+'/dep/dep.h','w').write('#pragma once\nnamespace legacy { struct Thing { int n = 1; }; }\n#define THING() Thing\n')
        b=values(s,std)
        if len(set(b))>1 or not b[0].isdigit(): print(f'{n:34} {std} {m:8} BEFORE {b}',flush=True); 
        p=call(SLIP,'migrate','run','--from','legacy','--to','acme','-j','1','--closed-world',*M[m],'--policy',r+'/policy','--db',r+'/db.json','--owned',s,'--readonly',s+'/dep','--store',r+'/st','--summary',r+'/q','--relative-to',s,'--patch',r+'/p',env=ENV)
        q=json.load(open(r+'/q')) if os.path.exists(r+'/q') else {}
        st=q.get('stop_reason','EXIT %d %s'%(p.returncode,p.stderr[-200:].replace('\n',' ')))
        if not(os.path.exists(r+'/p') and os.path.getsize(r+'/p')): print(f'{n:34} {std} {m:8} {st} nothing published {b}',flush=True); continue
        shutil.copytree(s,r+'/pre'); assert call('patch','-s','-p0','-i',r+'/p',cwd=s).returncode==0
        a=values(s,std); hh=[l for l in open(s+'/has.h') if 'template' in l or '(' in l or '=' in l]; kh=open(s+'/k.h').read()
        y={cc:syms(s,std,cc) for cc in ('clang++-19','g++-14')}
        sp=lambda z:'nocompile' if 'nocompile' in z[0]+z[1] else 'split' if z[0]!=z[1] else 'one'
        print(f"{n:34} {std} {m:8} {st} {'WRONG' if a!=b else 'same '} {b} -> {a} sym clang {sp(y['clang++-19'])} g++ {sp(y['g++-14'])} | stayer {'respelled' if '::acme' in open(s+'/has.h').read() or 'acme::' in open(s+'/has.h').read() else 'AS IT WAS'}{'' if 'namespace acme' in kh else ' KAS STAYS'}",flush=True)
