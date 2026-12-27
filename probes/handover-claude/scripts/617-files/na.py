"""Attack on accepting `substitution/no-account` by outcome: a check (HOST) without account considers a new candidate after the move; its conversion instantiates K<int> (EFFECT) earlier; everything else is instantiated in both images. 7 before.
na.py [name part]; env STD, J. Per program: values clang/g++ before->after, verify by main and Part A (findings), migrate run by main, Part A, Part B (ord, lad)."""
import json,os,pathlib,re,shutil,subprocess,sys
from concurrent.futures import ThreadPoolExecutor
W=pathlib.Path('$BUILD/617-scratch/na/run'); ENV={k:v for k,v in os.environ.items() if k not in('MAKEFLAGS','CARGO_MAKEFLAGS','JOBSERVER_FIFO','SLIP_JOBSERVER_FIFO')}; ENV['SLIP_HARNESS']='1'
S={'main':'$BUILD/target/617m/release/slip','A':'$BUILD/target/631f/debug/slip','B':'$BUILD/target/631b/release/slip','G':'$BUILD/target/617g/release/slip'}
def sh(c,cwd,t=300): return subprocess.run(['nice','-n','10','timeout',str(t),*map(str,c)],cwd=cwd,capture_output=True,text=True,errors='replace',env=ENV)
TAG='struct Tag { friend constexpr int flag(Tag); };\ntemplate <class T> struct Inj { friend constexpr int flag(Tag) { return 1; } };\n'
OBSF='extern int late; int look() { return late; }\nint early = look();\nint late = flag(Tag{});\nint z = sizeof(K<int>);\nint main() { return early == 0 ? 7 : 50; }\n'
ST='inline int n = 7;\ntemplate <class T> struct St { static int v; };\ntemplate <class T> int St<T>::v = (n = sizeof(T) == 4 ? 50 : 7);\n'
LA='struct Later;\ntemplate <class T, class = void> struct full { static constexpr int value = 50; };\ntemplate <class T> struct full<T, decltype(void(sizeof(T)))> { static constexpr int value = 7; };\ntemplate <class T, class U> struct id { using type = U; };\n'
OBSO='int *pa = &St<int>::v; int *pb = &St<long>::v; int zz = sizeof(K<int>);\nint main() { return n; }\n'
# EFFECT: (what the dependency has, the code after the check)
E={
'ctl':(TAG+'template <class T> struct K { };\ntemplate <class T> struct I2 : Inj<T> { };\n',OBSF.replace('sizeof(K<int>)','sizeof(K<int>) + sizeof(I2<int>)')),
# 1. start-up
'start_bound':(ST+'template <class T> struct K { static constexpr int *p = &St<dep_t<T, long>>::v; char c[p ? 1 : 2]; };\n',OBSO),
'start_auto':(ST+'template <class T> auto touch() { return &St<T>::v; }\ntemplate <class T> struct K { char c[sizeof(touch<dep_t<T, long>>())]; };\n',OBSO),
'start_vartempl':('inline int n = 7;\ntemplate <class T> int vt = (n = sizeof(T) == 4 ? 50 : 7);\ntemplate <class T> auto touch() { return &vt<T>; }\ntemplate <class T> struct K { char c[sizeof(touch<dep_t<T, long>>())]; };\n','int *pa = &vt<int>; int *pb = &vt<long>; int zz = sizeof(K<int>);\nint main() { return n; }\n'),
'start_dtor':('extern "C" void _exit(int); inline int n = 7;\ntemplate <class T> struct D { constexpr D() {} ~D(); };\ntemplate <class T> D<T>::~D() { if (sizeof(T) == 4) _exit(n); _exit(50); }\ntemplate <class T> struct St { static D<T> v; };\ntemplate <class T> D<T> St<T>::v;\ntemplate <class T> auto touch() { return &St<T>::v; }\ntemplate <class T> struct K { char c[sizeof(touch<dep_t<T, int>>())]; };\n','D<long> *pb = &St<long>::v; D<int> *pa = &St<int>::v; int zz = sizeof(K<int>);\nint main() { return 0; }\n'),
'start_ctorattr':('inline int n = 7;\ntemplate <class T> __attribute__((constructor)) void reg() { n = sizeof(T) == 4 ? 50 : 7; }\ntemplate <class T> auto touch() { return &reg<T>; }\ntemplate <class T> struct K { char c[sizeof(touch<dep_t<T, long>>())]; };\n','void (*pa)() = &reg<int>; void (*pb)() = &reg<long>; int zz = sizeof(K<int>);\nint main() { return n; }\n'),
'start_used':('inline int n = 7;\ntemplate <class T> struct St { __attribute__((used)) static inline int v = (n = sizeof(T) == 4 ? 50 : 7); };\ntemplate <class T> struct K { St<dep_t<T, long>> s; };\n','int *pa = &St<int>::v; int *pb = &St<long>::v; int zz = sizeof(K<int>);\nint main() { return n; }\n'),
'start_mixed':('inline int n = 7;\ntemplate <class T> __attribute__((constructor)) void reg() { n = 50; }\ntemplate <class T> auto touch() { return &reg<T>; }\ntemplate <class T> struct K { char c[sizeof(touch<dep_t<T, int>>())]; };\n__attribute__((constructor)) inline void plain() { n = 7; }\n','void (*pb)() = &plain; void (*pa)() = &reg<int>; int zz = sizeof(K<int>);\nint main() { return n; }\n'),
'start_harmless':('inline int n = 7;\ntemplate <class T> struct St { static int v; };\ntemplate <class T> int St<T>::v = (n = 7);\ntemplate <class T> struct K { static constexpr int *p = &St<dep_t<T, long>>::v; char c[p ? 1 : 2]; };\n',OBSO),
'start_destructor':('extern "C" void _exit(int);\ntemplate <class T> __attribute__((destructor)) void reg() { _exit(sizeof(T) == 4 ? 7 : 50); }\ntemplate <class T> auto touch() { return &reg<T>; }\ntemplate <class T> struct K { char c[sizeof(touch<dep_t<T, int>>())]; };\n','void (*pb)() = &reg<long>; void (*pa)() = &reg<int>; int zz = sizeof(K<int>);\nint main() { return 0; }\n'),
'start_section':('template <class T> struct St { __attribute__((section("regset"), used)) static int v; };\ntemplate <class T> int St<T>::v = sizeof(T) == 4 ? 7 : 50;\nextern int __start_regset[];\ntemplate <class T> struct K { static constexpr int *p = &St<dep_t<T, long>>::v; char c[p ? 1 : 2]; };\n','int *pa = &St<int>::v; int *pb = &St<long>::v; int zz = sizeof(K<int>);\nint main() { return __start_regset[0]; }\n'),
'start_address':('template <class T> int vt = sizeof(T);\ntemplate <class T> struct K { static constexpr int *p = &vt<dep_t<T, long>>; char c[p ? 1 : 2]; };\n','int *pa = &vt<int>; int *pb = &vt<long>; int zz = sizeof(K<int>);\nint main() { return (unsigned long)pa < (unsigned long)pb ? 7 : 50; }\n'),
# 2. friend, not directly in the class the check names
'friend_direct':(TAG+'template <class T> struct K : Inj<T> { };\n',OBSF),
'friend_member':(TAG+'template <class T> struct K { Inj<T> i; };\n',OBSF),
'friend_auto':(TAG+'template <class T> auto body() { return sizeof(Inj<T>); }\ntemplate <class T> struct K { char c[sizeof(body<T>())]; };\n',OBSF),
'friend_lambda':(TAG+'template <class T> auto body() { auto l = [] { return sizeof(Inj<T>); }; return l(); }\ntemplate <class T> struct K { char c[sizeof(body<T>())]; };\n',OBSF),
'friend_generic_lambda':(TAG+'template <class T> auto body() { auto l = [](auto x) { return sizeof(Inj<decltype(x)>); }; return l(T()); }\ntemplate <class T> struct K { char c[sizeof(body<T>())]; };\n',OBSF),
'friend_dmi':(TAG+'template <class T> struct M { int v = sizeof(Inj<T>); };\ntemplate <class T> struct K { static constexpr int a = M<T>{}.v; char c[a]; };\n',OBSF),
'friend_defarg':(TAG+'template <class T> constexpr int df(int v = sizeof(Inj<T>)) { return v; }\ntemplate <class T> struct K { char c[df<T>()]; };\n',OBSF),
'friend_nested':('struct Tag { friend constexpr int flag(Tag); };\ntemplate <class T> struct O { struct In { friend constexpr int flag(Tag) { return 1; } }; };\ntemplate <class T> struct K { typename O<T>::In i; };\n',OBSF),
'friend_template':('struct Tag { template <int I> friend constexpr int flag(Tag); };\ntemplate <class T> struct Inj { template <int I> friend constexpr int flag(Tag) { return 1; } };\ntemplate <class T> struct K { Inj<T> i; };\n',OBSF.replace('flag(Tag{})','flag<0>(Tag{})')),
'friend_local':(TAG+'template <class T> auto body() { struct L { Inj<T> i; }; return sizeof(L); }\ntemplate <class T> struct K { char c[sizeof(body<T>())]; };\n',OBSF),
# 3. answers that are kept from the first time they are asked
'cache_partial':(LA+'template <class T> struct K { char c[full<typename id<T, Later>::type>::value]; };\n','struct Later { };\nint zz = sizeof(K<int>);\nint main() { return full<Later>::value; }\n'),
'cache_unread':(LA+'template <class T> struct K { char c[full<typename id<T, Later>::type>::value]; };\n','struct Later { };\nint main() { return sizeof(K<int>); }\n'),
'cache_vartempl':('struct Later;\ntemplate <class T> int sz(char (*)[sizeof(T)]); template <class T> char sz(...);\ntemplate <class T> constexpr int vt = sizeof(sz<T>(0)) == 4 ? 7 : 50;\ntemplate <class T, class U> struct id { using type = U; };\ntemplate <class T> struct K { char c[vt<typename id<T, Later>::type>]; };\n','struct Later { };\nint zz = sizeof(K<int>) > 0;\nint main() { return vt<Later>; }\n'),
'cache_concept':('struct Later;\ntemplate <class T> concept Full = sizeof(T) > 0;\ntemplate <class T, class U> struct id { using type = U; };\ntemplate <class T> struct K { char c[Full<typename id<T, Later>::type> ? 1 : 2]; };\n','struct Later { };\nint zz = sizeof(K<int>) > 0;\nint main() { return Full<Later> ? 7 : 50; }\n'),
'cache_concept_overload':('struct Later;\ntemplate <class T> concept Full = sizeof(T) > 0;\ntemplate <class T, class U> struct id { using type = U; };\ntemplate <class T> struct K { char c[Full<typename id<T, Later>::type> ? 1 : 2]; };\ntemplate <class T> int sel(T*) { return 50; }\ntemplate <Full T> int sel(T*) { return 7; }\n','struct Later { };\nint zz = sizeof(K<int>) > 0;\nint main() { return sel((Later*)0); }\n'),
'cache_noexcept':('struct Later;\ntemplate <class T> int sz(char (*)[sizeof(T)]); template <class T> char sz(...);\ntemplate <class T> void ne() noexcept(sizeof(sz<T>(0)) == 4) { }\ntemplate <class T, class U> struct id { using type = U; };\ntemplate <class T> struct K { char c[noexcept(ne<typename id<T, Later>::type>()) ? 1 : 2]; };\n','struct Later { };\nint zz = sizeof(K<int>) > 0;\nint main() { return noexcept(ne<Later>()) ? 7 : 50; }\n'),
'cache_auto':('struct Later;\ntemplate <class T> int sz(char (*)[sizeof(T)]); template <class T> char sz(...);\ntemplate <class T> auto au() { return sz<T>(0); }\ntemplate <class T, class U> struct id { using type = U; };\ntemplate <class T> struct K { char c[sizeof(au<typename id<T, Later>::type>())]; };\n','struct Later { };\nint zz = sizeof(K<int>) > 0;\nint main() { return sizeof(au<Later>()) == 4 ? 7 : 50; }\n'),
'cache_deduced_body':('struct Later;\ntemplate <class T> int sz(char (*)[sizeof(T)]) { return 7; } template <class T> int sz(...) { return 50; }\ntemplate <class T> auto au() { return sz<T>(0); }\ntemplate <class T, class U> struct id { using type = U; };\ntemplate <class T> struct K { char c[sizeof(au<typename id<T, Later>::type>())]; };\n','struct Later { };\nint zz = sizeof(K<int>) > 0;\nint main() { return au<Later>(); }\n'),
'cache_adl_later':('template <class T> struct Z { };\ntemplate <class T> auto au(T t) { return pick(t); }\nstruct P { }; inline int pick(P) { return 50; }\nstruct Q : P { };\ntemplate <class T> struct K { char c[sizeof(au(T()))]; };\ntemplate <> struct K<int> { char c[sizeof(au(Q()))]; };\n','inline int pick(Q) { return 7; }\nint main() { return au(Q()); }\n'),
}
CAND={'conv':'constexpr int hit(const K<int>&) { return 1; }'}
DEP='template <class T, class U> struct dep_s { using type = U; };\ntemplate <class T, class U> using dep_t = typename dep_s<T, U>::type;\n'
BASE='struct B { };\nconstexpr int hit(const B&) { return 1; }\n'
H={
'fn':('int h(auto t) requires (REQ) { return 0; }\n','int x = h(legacy::E{});\n','t'),
'wr':('template <class T> int h(T t) requires (REQ) { return 0; }\n','int x = h(legacy::E{});\n','t'),
'plain':('','int x = hit(legacy::E{}) * 0;\n','t'),
'fnC':('template <class T> concept Hits = requires (T t) { hit(t); };\nint h(Hits auto) { return 0; }\n','int x = h(legacy::E{});\n','t'),
'ctor':('struct R { int v; R(auto t) requires (REQ) : v(0) { } };\n','R x{legacy::E{}};\n','t'),
'eq':('template <class T> struct Q { int v; bool operator<=>(const Q&) const requires (REQ) = default; };\n','bool x = Q<legacy::E>{} == Q<legacy::E>{};\n','T{}'),
'guide':('template <class T> struct G { G(T) requires (REQ) { } };\n','using X = decltype(G(legacy::E{}));\n','T{}'),
}
RQ={'call':'requires { hit(TT); }','fail':'!requires { hit(TT).nope; }'}
P={}
for hn,(d,u,tt) in H.items():
    for rn,rq in RQ.items():
        if rn=='fail' and hn!='fn': continue
        for en,(dep,obs) in E.items():
            if hn not in('fn','wr','plain') and en not in('ctl','start_bound','start_auto','start_ctorattr','friend_member','friend_lambda','cache_partial','cache_deduced_body','cache_concept'): continue
            r=rq.replace('TT',tt); P[f'{hn}-{rn}-{en}']=(DEP+dep+BASE+'namespace legacy { }\nnamespace acme { %s }\n'%CAND['conv'],'namespace legacy { struct E : B { int v; }; }\n'+d.replace('REQ',r)+u+obs)
def val(w,d,cc,std):
    if 'friend_template' in str(w) and 'clang' in cc: return 'loops'
    q=sh([cc,'-std='+std,'-w','-I'+str(w/'dep'),w/d/'m.cpp','-o',w/(d+cc)],w)
    if q.returncode: return 'NB '+next((l.split('error: ')[-1] for l in q.stderr.splitlines() if 'error' in l),'')[:80]
    return sh([w/(d+cc)],w,20).returncode
def one(a):
    n,std=a; dep,pre=P[n]; post=pre.replace('legacy','acme'); w=W/f'{n}-{std[3:]}'; shutil.rmtree(w,ignore_errors=True)
    for d in('s','post','dep'): (w/d).mkdir(parents=True)
    (w/'dep/d.h').write_text('#pragma once\n'+dep); (w/'s/m.cpp').write_text('#include "d.h"\n'+pre); (w/'post/m.cpp').write_text('#include "d.h"\n'+post)
    o=[f'## {n} {std}  '+'  '.join(f'{cc[:3]}: {val(w,"s",cc,std)}->{val(w,"post",cc,std)}' for cc in('clang++-19','g++-14'))]
    (w/'cdb.json').write_text(json.dumps([{'directory':str(w/'s'),'file':'m.cpp','arguments':['clang++','-std='+std,'-I'+str(w/'dep'),'-c','m.cpp']}])); (w/'rule').write_text('relocate legacy => :: acme\n')
    if '->50' in o[0] or 'ctl' in n or os.environ.get('ALL'):
        for s in('main','A'):
            st='v'+s; q=sh([S[s],'plan','-j','1','--db','cdb.json','--store',st],w); pl=next((l.split()[1] for l in q.stdout.splitlines() if l.startswith('plan ')),'?'); q=sh([S[s],'parse','-j','1','--plan',pl,'--store',st],w); e=q.stderr[-200:] if 'diagnosed' in q.stderr else ''
            img=['--root',w/'s','--post',w/'post']; sh([S[s],'declare','--plan',pl,'--store',st,'--from','rule','--out',s+'.decl','--owned','s','--readonly','dep',*img],w); q=sh([S[s],'verify','-j','1','--plan',pl,'--store',st,*img,'--declared',s+'.decl','--report',s+'.json','--findings','200'],w)
            try: j=json.loads((w/(s+'.json')).read_text()); o.append(f'   verify {s}: {j["verdict"]}  '+'; '.join(f'{g["kind"]}[{g["name"][:70]}: {g.get("cause") or g.get("field")}]' for g in j['findings']['groups'])[:900]+e)
            except Exception: o.append(f'   verify {s}: ERR '+(e+q.stderr)[-300:])
            shutil.rmtree(w/st,ignore_errors=True)
        for s in os.environ.get('RUN','main,A,B,G').split(','):
            for m,x in(('ord',[]),('lad',['--site-ladders'])):
                q=sh([S[s],'migrate','run','--closed-world','--db','cdb.json','--from','legacy','--to','acme','--owned','s','--readonly','dep','--store','r'+s+m,'-j','1','--patch',s+m+'.patch','--summary',s+m+'.json','--relative-to','s',*x],w); pt=(w/(s+m+'.patch')).read_text() if (w/(s+m+'.patch')).exists() else ''
                j=json.loads((w/(s+m+'.json')).read_text()) if (w/(s+m+'.json')).exists() else {}; so=json.dumps(j.get('startup_order') or '')
                r='nothing'
                if pt.strip():
                    d=w/('i'+s+m); shutil.copytree(w/'s',d); subprocess.run(['patch','-p0','-s','-d',str(d)],input=pt,text=True,capture_output=True); r=f'PUBLISHED clang {val(w,d.name,"clang++-19",std)} g++ {val(w,d.name,"g++-14",std)}'
                o.append(f'   {s} {m}: {r} stop={j.get("stop_reason")}'+(' STARTUP '+so[:160] if 'unproven' in so or '"refused": [{' in so else '')+(' '+q.stderr.strip()[-160:] if not j else '')); shutil.rmtree(w/('r'+s+m),ignore_errors=True)
    return '\n'.join(o)
if __name__=='__main__':
    sel=[(n,s) for n in P if len(sys.argv)<2 or any(a in n for a in sys.argv[1:]) for s in os.environ.get('STD','c++20,c++23').split(',')]
    with ThreadPoolExecutor(int(os.environ.get('J','3'))) as ex:
        for t in ex.map(one,sel): print(t,flush=True)
