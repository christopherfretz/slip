# attacks on "one namespace before, one after, nothing told": answers of three binaries, values of four compilers
import subprocess,os,json,sys,shutil,itertools
from concurrent.futures import ThreadPoolExecutor
BIN={'main':'$BUILD/target/main-01ba21a98e/release/slip','head':'$BUILD/scratch/bin/slip-622-3142c82482','new':os.environ.get('NEW','$BUILD/target/622/release/slip')}
R0='relocate legacy::Mine => acme :: =\n'
P={}
ST='namespace legacy { struct Stay {}; }\n'
def p(name,pre,post,rule=R0,**more): P[name]=(ST+pre,ST+post,rule+more.pop('add',''),more)
def mv(name,body,tail,tail2=None,head='',**k):
    # body moves from legacy to acme with Mine; acme exists already through head/A
    a='namespace acme { struct A {}; }\n'+head
    p(name,a+'namespace legacy { struct Mine { int k; };\n'+body+' }\n'+tail, a+'namespace acme { struct Mine { int k; };\n'+(k.pop('body2',body))+' }\n'+(tail2 or tail.replace('legacy::','acme::')),**k)
C='extern "C" int c(int a) { return a + 1; }'
K='extern "C" constexpr int c(int a) { return a + 1; }'
mv('plain',C,'int main() { return legacy::c(1); }')
mv('constexpr-bound',K,'int b[legacy::c(2)]; int main() { return sizeof b / sizeof b[0]; }')
mv('constexpr-targ',K,'template<int N> int t() { return N; } int main() { return t<legacy::c(2)>(); }')
mv('constexpr-if',K+' extern "C" int d(int); ','int main() { if constexpr (legacy::c(2) == 3) return 5; else return 6; }')
mv('default','extern "C" int c(int a = 3) { return a; }','int main() { return legacy::c(); }')
mv('default-other','extern "C" int c(int a = 3) { return a; }','int main() { return legacy::c(); }',body2='extern "C" int c(int a = 4) { return a; }')
mv('default-redecl','extern "C" int c(int a); extern "C" int c(int a = 3); extern "C" int c(int a) { return a; }','int main() { return legacy::c(); }')
mv('default-constexpr','extern "C" constexpr int c(int a = 3) { return a; }','int b[legacy::c()]; int main() { return sizeof b / 4; }')
mv('dest-overload-same',C,'int main() { return legacy::c(1); }',head='namespace acme { int c(long) { return 40; } }\n')
mv('dest-overload-taken',C,'int main() { return legacy::c(1L); }',head='namespace acme { int c(long) { return 40; } }\n')
mv('dest-overload-steals',C,'int main() { return acme::c(1); }',head='namespace acme { int c(long) { return 40; } }\n')
mv('dest-template-same',C,'int main() { return legacy::c(1); }',head='namespace acme { template<class T> int c(T) { return 40; } }\n')
mv('dest-template-taken',C,"int main() { return legacy::c('a'); }",head='namespace acme { template<class T> int c(T) { return 40; } }\n')
mv('dest-template-steals',C,'int main() { return acme::c(1); }',head='namespace acme { template<class T> int c(T) { return 40; } }\n')
mv('dest-adl-fn-steals','extern "C" int c(const acme::A*) { return 2; }','int main() { acme::A a; return c(&a); }',head='namespace acme { int c(const void*) { return 40; } }\n')
mv('dest-adl-template','extern "C" int c(const acme::A*) { return 2; }','template<class T> int t(T* x) { return c(x); } int main() { acme::A a; return t(&a); }',head='namespace acme { template<class T> int c(T*, int = 1) { return 40; } }\n')
mv('adl-own-class','extern "C" int c(const Mine* m) { return m->k; }','int main() { legacy::Mine m{7}; return c(&m); }')
mv('adl-own-class-template','extern "C" int c(const Mine* m) { return m->k; }','template<class T> int t(T* x) { return c(x); } int main() { legacy::Mine m{7}; return t(&m); }')
mv('adl-lost','extern "C" int c(const O*) { return 2; }','int main() { legacy::O o; return c(&o); }','int main() { legacy::O o; return c(&o); }',head='namespace legacy { struct O {}; }\nusing legacy::O;\nint c(const void*, int = 0) ;\nint c(const void*, int) { return 40; }\n')
mv('hide-global',C,'namespace acme { int u() { return c(1L); } } int main() { return acme::u(); }',head='int c(long) ;\nint c(long) { return 40; }\n')
mv('hide-in-legacy',C,'namespace legacy { int u() { return c(1L); } } int main() { return legacy::u(); }','namespace legacy { int u() { return c(1L); } } int main() { return legacy::u(); }',head='int c(long) ;\nint c(long) { return 40; }\n')
S='namespace acme { template<class T> constexpr int has(...) { return 1; } template<class T> constexpr auto has(int) -> decltype(c(T()), 0) { return 2; } }\n'
mv('sfinae-adl','extern "C" int c(const acme::A*);','int main() { return acme::has<acme::A*>(0); }',head=S)
mv('requires-adl','extern "C" int c(const acme::A*);','int main() { return h<acme::A*>; }',head='template<class T> constexpr int h = requires(T t) { c(t); } ? 2 : 1;\n')
mv('requires-qualified','extern "C" int c(int);','template<class T> constexpr int h = requires(T t) { acme::c(t); } ? 2 : 1; int main() { return h<int>; }',head='namespace acme { void c(A); }\n')
mv('using-decl',C,'using legacy::c; int main() { return c(1); }')
mv('using-decl-block',C,'int main() { using legacy::c; return c(1); }')
mv('using-decl-block-default','extern "C" int c(int a = 3) { return a; }','int main() { using legacy::c; return c(); }')
mv('using-dir',C,'using namespace legacy; int main() { return c(1); }','using namespace acme; int main() { return c(1); }')
mv('using-dir-block',C,'int main() { using namespace legacy; return c(1); }','int main() { using namespace acme; return c(1); }')
mv('using-dir-both',C,'using namespace legacy; using namespace acme; int main() { return c(1); }','using namespace legacy; using namespace acme; int main() { return c(1); }',head='namespace legacy { struct O {}; }\n')
mv('using-dir-brings',C,'using namespace acme; int c(long) { return 40; } int main() { return c(1); }')
mv('using-dir-drops',C,'using namespace legacy; int c(long) { return 40; } int main() { return c(1); }','using namespace legacy; int c(long) { return 40; } int main() { return c(1); }',head='namespace legacy { struct O {}; }\n')
mv('using-decl-into-acme',C,'namespace acme { using legacy::c; } int main() { return acme::c(1); }','int main() { return acme::c(1); }')
mv('block-same-ns','extern "C" { int c(int); int g() { int c(int); return c(1); } int c(int a) { return a + 1; } }','int main() { return legacy::g(); }')
mv('block-same-ns-default','extern "C" { int c(int); int g() { int c(int = 4); return c(); } int c(int a) { return a + 1; } }','int main() { return legacy::g(); }')
mv('block-in-beta',C,'namespace beta { extern "C" { int g() { int c(int); return c(1); } } } int main() { return beta::g(); }')
mv('block-in-beta-default',C,'namespace beta { extern "C" { int g() { int c(int = 5); return c(); } } } int main() { return beta::g(); }')
mv('block-stays',C,'namespace legacy { extern "C" { int g() { int c(int); return c(1); } } } int main() { return legacy::g(); }','namespace legacy { extern "C" { int g() { int c(int); return c(1); } } } int main() { return legacy::g(); }')
mv('friend-in-beta',C,'namespace beta { extern "C" { struct S { friend int c(int); }; } } int main() { return legacy::c(1); }')
mv('parted',C,'int main() { return legacy::c(1); }','namespace beta { extern "C" int c(int); } int main() { return beta::c(1); }')
mv('parted-constexpr',K,'int b[legacy::c(2)]; int main() { return sizeof b / 4; }','namespace beta { extern "C" constexpr int c(int); } int main() { return __builtin_constant_p(beta::c(2)) + 3; }')
mv('joined',C,'namespace beta { extern "C" int c(int); } int main() { return beta::c(1); }','int main() { return acme::c(1); }')
mv('joined-default','extern "C" int c(int a = 3) { return a; }','namespace beta { extern "C" int c(int = 6); } int main() { return beta::c(); }','int main() { return acme::c(); }')
mv('swapped',C+' ','namespace beta { extern "C" int c(int); } int main() { return beta::c(1); }','int main() { return beta::c(1); }',body2='extern "C" int c(int);',)
P['swapped']=(P['swapped'][0],P['swapped'][1].replace('int main','namespace beta { extern "C" int c(int a) { return a + 1; } }\nint main'),)+P['swapped'][2:]
mv('swapped-constexpr',K,'namespace beta { extern "C" constexpr int c(int); } int main() { return __builtin_constant_p(legacy::c(2)); }','int main() { return 0; }',body2='extern "C" constexpr int c(int);')
P['swapped-constexpr']=(P['swapped-constexpr'][0],P['swapped-constexpr'][1].replace('int main() { return 0; }','namespace beta { extern "C" constexpr int c(int a) { return a + 1; } }\nint main() { return __builtin_constant_p(acme::c(2)); }'),)+P['swapped-constexpr'][2:]
B2='int c2(); '
for n,u in (('two-units-one-stays','return legacy::c(2);'),):
    pre='namespace acme { struct A {}; }\nnamespace legacy { struct Mine { int k; };\n%s }\nint u2(); int main() { return legacy::c(1) * 10 + u2(); }'
    p(n,pre%C,pre.replace('legacy','acme')%C,b=('namespace legacy { extern "C" int c(int); }\nint u2() { return legacy::c(2); }',)*2)
    I='extern "C" inline constexpr int c(int a) { return a + 1; }'
    p(n+'-constexpr',pre%I,pre.replace('legacy','acme')%I,b=('namespace legacy { %s }\nint u2() { int b[legacy::c(2)]; return sizeof b / 4; }'%I,)*2)
    D='extern "C" int c(int a = 3) { return a; }'
    p(n+'-default',(pre%D).replace('c(1)','c()'),(pre.replace('legacy','acme')%D).replace('c(1)','c()'),b=('namespace legacy { extern "C" int c(int a = 5); }\nint u2() { return legacy::c(); }',)*2)
H='namespace %s { extern "C" int c(int); }\n'
HH='struct Mine { int k; }; extern "C" int c(int); }\n'
p('two-units-header','#include "h.h"\nnamespace acme { struct A {}; } namespace legacy { '+C+' }\nint u2(); int main() { return legacy::c(1) * 10 + u2(); }','#include "h.h"\nnamespace acme { struct A {}; } namespace acme { '+C+' }\nint u2(); int main() { return acme::c(1) * 10 + u2(); }',h=('namespace legacy { '+HH,'namespace acme { '+HH),b=('#include "h.h"\nint u2() { return legacy::c(2); }','#include "h.h"\nint u2() { return acme::c(2); }'))
p('two-units-header-left','#include "h.h"\nnamespace acme { struct A {}; } namespace legacy { '+C+' }\nint u2(); int main() { return legacy::c(1) * 10 + u2(); }','#include "h.h"\nnamespace acme { struct A {}; } namespace acme { '+C+' }\nint u2(); int main() { return acme::c(1) * 10 + u2(); }',h=('namespace legacy { '+HH,'namespace acme { struct Mine { int k; }; } namespace legacy { extern "C" int c(int); }\n'),b=('#include "h.h"\nint u2() { return legacy::c(2); }',)*2)
mv('var','extern "C" { int v = 3; }','int main() { return legacy::v; }')
mv('var-const','extern "C" { extern const int v = 3; }','int b[legacy::v]; int main() { return sizeof b / 4; }')
mv('var-constexpr','extern "C" { inline constexpr int v = 3; }','int b[legacy::v]; int main() { return sizeof b / 4; }')
mv('var-array','extern "C" { int v[3] = {}; }','int main() { return sizeof legacy::v / 4; }')
mv('var-array-declared-then-bound','extern "C" { extern int v[]; } template<class T> constexpr int s = 1; template<class T> constexpr int s<T[]> = 2; int n = s<decltype(v)>; extern "C" { int v[3] = {}; }','int main() { return legacy::n; }',add='relocate legacy::n => acme :: =\nrelocate legacy::s => acme :: =\n')
mv('var-hide-global','extern "C" { int v = 3; }','namespace acme { int u() { return v; } } int main() { return acme::u(); }',head='inline namespace n { int v = 9; }\n')
mv('var-in-beta-too','extern "C" { int v = 3; }','namespace beta { extern "C" { extern int v; } } int main() { return beta::v; }')
mv('var-parted','extern "C" { extern const int v = 3; }','int main() { return __builtin_constant_p(legacy::v); }','namespace beta { extern "C" { extern const int v; } } int main() { return __builtin_constant_p(beta::v); }')
mv('pretty','extern "C" int c(int) { return sizeof __PRETTY_FUNCTION__; }','int main() { return legacy::c(1); }')
mv('pretty-local-class','extern "C" int c(int) { struct L { static int f() { return sizeof __PRETTY_FUNCTION__; } }; return L::f(); }','int main() { return legacy::c(1); }')
mv('pretty-lambda','extern "C" int c(int) { return [] { return (int)sizeof __PRETTY_FUNCTION__; }(); }','int main() { return legacy::c(1); }')
mv('pretty-targ',C,'template<auto F> int t() { return sizeof __PRETTY_FUNCTION__; } int main() { return t<&legacy::c>(); }')
mv('pretty-targ-var','extern "C" { int v = 3; }','template<auto F> int t() { return sizeof __PRETTY_FUNCTION__; } int main() { return t<&legacy::v>(); }')
mv('func','extern "C" int c(int) { return sizeof __func__; }','int main() { return legacy::c(1); }')
mv('assert-macro','extern "C" int c(int) { return sizeof STR; }','int main() { return legacy::c(1); }',head='#define STR __PRETTY_FUNCTION__\n')
p('global-to-acme','namespace acme { struct A {}; }\nnamespace legacy { struct Mine {}; }\n'+C+'\nint main() { return ::c(1); }','namespace acme { struct A {}; struct Mine {};\n'+C+' }\nint main() { return acme::c(1); }')
p('legacy-to-global','namespace acme { struct A {}; }\nnamespace legacy { struct Mine {}; '+C+' }\nint main() { return legacy::c(1); }','namespace acme { struct A {}; struct Mine {}; }\n'+C+'\nint main() { return ::c(1); }')
p('two-functions-cross','namespace legacy { struct Mine {}; '+C+' }\nnamespace acme { extern "C" int d(int a) { return a + 5; } }\nint main() { return legacy::c(1) * 10 + acme::d(1); }','namespace legacy { extern "C" int d(int a) { return a + 5; } }\nnamespace acme { struct Mine {}; '+C+' }\nint main() { return acme::c(1) * 10 + legacy::d(1); }')
p('inline-ns','namespace acme { struct A {}; }\nnamespace legacy { struct Mine {}; inline namespace v1 { '+C+' } }\nint main() { return legacy::c(1); }','namespace acme { struct A {}; struct Mine {}; '+C+' }\nint main() { return acme::c(1); }')
p('to-unnamed','namespace acme { struct A {}; }\nnamespace legacy { struct Mine {}; '+C+' }\nint main() { return legacy::c(1); }','namespace acme { struct A {}; struct Mine {}; }\nnamespace { '+C+' }\nint main() { return c(1); }')
mv('other-body',C,'int main() { return legacy::c(1); }',body2='extern "C" int c(int a) { return a + 2; }')
mv('declared-becomes-defined','extern "C" int c(int);','extern "C" int c(int a) { return a; } int main() { return legacy::c(1); }')
mv('dest-adl-template-steals','extern "C" int c(const acme::A*) { return 2; }','template<class T> int t(T* x) { return c((const T*)x); } int main() { acme::A a; return t(&a); }',head='namespace acme { int c(const void*, int = 1) { return 40; } }\n')
mv('noexcept-operand','extern "C" int c(int) noexcept;','int main() { return noexcept(acme::c(1)); }',head='namespace acme { int c(long); }\n')
mv('sizeof-operand','extern "C" char c(int);','int main() { return sizeof(acme::c(1)); }',head='namespace acme { int c(long); }\n')
mv('address-overloaded',C,'int main() { int (*f)(int) = &acme::c; return f(1); }',head='namespace acme { template<class T> int c(T) { return 40; } }\n')
mv('concept-adl','extern "C" int c(const acme::A*);','int f(...) { return 1; } template<class T> requires H<T> int f(T) { return 2; } int main() { return f((acme::A*)0); }',head='template<class T> concept H = requires(T t) { c(t); };\n')
mv('template-uninstantiated',C,'template<class T> int t(T x) { return acme::c(x); } int main() { return t(1); }',head='namespace acme { int c(long) { return 40; } }\n')
mv('template-default-arg','extern "C" int c(int a = 3) { return a; }','template<class T> int t() { return legacy::c(); } int main() { return t<int>(); }')
mv('weak','extern "C" __attribute__((weak)) int c(int a) { return a; }','int main() { return legacy::c(5); }')
mv('asm-label','extern "C" int c(int a) asm("cc"); extern "C" int c(int a) { return a; }','int main() { return legacy::c(5); }')
mv('nodef-inline-both','extern "C" inline int c(int a) { static int n = 4; return n += a; }','int main() { legacy::c(1); return legacy::c(1); }')
mv('auto-return','extern "C" auto c(int a) { return a; }','int main() { return legacy::c(5); }')
mv('friend-of-moved','extern "C" { struct S { friend int c(const S*) { return 6; } int x; }; }','int main() { legacy::S s; return c(&s); }',add='relocate legacy::S => acme :: =\n')
mv('friend-of-stayer','struct Pad {};','namespace legacy { extern "C" { struct S { friend int c(const S*) { return 6; } int x; }; } } int main() { legacy::S s; return c(&s); }','namespace legacy { extern "C" { struct S { friend int c(const S*) { return 6; } int x; }; } } int main() { legacy::S s; return c(&s); }',add='relocate legacy::Pad => acme :: =\n')
mv('own-line',C,'int main() { return legacy::c(1); }',add='relocate legacy::c(int) => acme :: =\n')
mv('stayer-line',C,'int main() { return legacy::c(1); }',add='stayer legacy::c(int)\n')
mv('stayer-line-stays','struct Pad {};','namespace legacy { '+C+' } int main() { return legacy::c(1); }','namespace legacy { '+C+' } int main() { return legacy::c(1); }',add='stayer legacy::c(int)\nrelocate legacy::Pad => acme :: =\n')
only=sys.argv[1:]
def run(n):
    pre,post,rule,more=P[n]; w='$BUILD/622-scratch/att/'+n
    if os.path.exists(w): shutil.rmtree(w)
    f={'a.cpp':(pre,post)}
    if 'b' in more: f['b.cpp']=more['b']
    if 'h' in more: f['h.h']=more['h']
    for i,d in ((0,'pre'),(1,'post')):
        os.makedirs(w+'/'+d)
        for k,v in f.items(): open(f'{w}/{d}/{k}','w').write(v[i]+'\n')
    open(w+'/rule','w').write(rule)
    cpp=[k for k in f if k.endswith('.cpp')]
    out={}
    for d in('pre','post'):
        o={}
        for cc in('clang++-19','clang++-22','g++-13','g++-14'):
            for O in('-O0','-O2'):
                e=f'{w}/x-{d}-{cc}{O}'; r=subprocess.run([cc,'-std=c++23',O,'-w','-I'+w+'/'+d,'-o',e]+[f'{w}/{d}/{k}' for k in cpp],capture_output=True,text=True)
                o[cc[:3]+cc[-2:]+O]=subprocess.run([e]).returncode if r.returncode==0 else 'X:'+([l for l in r.stderr.splitlines() if 'error' in l or 'undefined' in l] or ['?'])[0].split('error: ')[-1][:70]
        out[d]=o
    ans={}
    for b,bp in BIN.items():
        s=f'{w}/{b}'; os.makedirs(s); src=w+'/pre'
        json.dump([{'directory':src,'file':f'{src}/{k}','arguments':['clang++-19','-std=c++23','-I'+src,'-c',f'{src}/{k}']} for k in cpp],open(s+'/c.json','w'))
        R=lambda *a:subprocess.run([bp,*a],capture_output=True,text=True)
        q=R('parse','--db',s+'/c.json','--store',s+'/st','--owned',src,'-j','1')
        pl=next((l[5:] for l in q.stdout.splitlines() if l.startswith('plan ')),'?')
        d=R('declare','--plan',pl,'--store',s+'/st','--from',w+'/rule','--out',s+'/d.decl','--owned',src,'--root',src,'--post',w+'/post')
        if d.returncode: ans[b]='DECLARE '+(d.stdout+d.stderr)[-110:].strip(); continue
        v=R('verify','--plan',pl,'--store',s+'/st','--declared',s+'/d.decl','--root',src,'--post',w+'/post','-j','1','--findings','20')
        L=v.stdout.splitlines(); ver=[l[8:] for l in L if l.startswith('verdict')]
        ans[b]=(ver or [(v.stdout+v.stderr)[-200:]])[0]+''.join('; '+' '.join(l.split()[1:2]+l.split(' observers ')[-1].split()[1:]) for l in L if l.startswith('finding ') and ' observers ' in l)
    return n,out,ans
def show(o):
    v=set(map(str,o.values())); return v.pop() if len(v)==1 else str(o)
with ThreadPoolExecutor(5) as ex:
    for n,out,ans in ex.map(run,only or P):
        a,b=out['pre'],out['post']; same='SAME' if all(a[k]==b[k] and str(a[k])[0]!='X' for k in a) else 'DIFF'
        flag='  <<<<< WRONG' if ans['new']=='verified' and same=='DIFF' else ''
        print(f'== {n} {same} {show(a)} -> {show(b)}{flag}')
        for k,v in ans.items(): print('   ',k,v)
        sys.stdout.flush()
