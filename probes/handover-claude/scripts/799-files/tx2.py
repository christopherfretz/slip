# tx.py <slip> <out> [case...]: changed texts by function (WP-799)
import sys,os,json,shutil,subprocess
from concurrent.futures import ThreadPoolExecutor
B,W=sys.argv[1],os.path.abspath(sys.argv[2]); want=sys.argv[3:]
env={k:v for k,v in os.environ.items() if k not in('MAKEFLAGS','CARGO_MAKEFLAGS','JOBSERVER_FIFO')}; env['SLIP_HARNESS']='1'
DEP='''#pragma once
namespace neu { struct Taken { int v = 1; }; }
extern "C" int strcmp(const char*, const char*);
extern int bad;
extern const char* volatile sink;
__attribute__((noinline,noclone)) inline bool cmp(const char* a, const char* b, bool ok) { sink = a; sink = b; if (!ok) ++bad; return a[0] != 0 && b[0] != 0; }
__attribute__((noinline,noclone)) inline bool act(const char* a, bool ok) { sink = a; if (*sink != 'o') ++bad; return ok; }
#define EXPECT(A, B) if (cmp(#A, #B, (A) == (B))) ; else ++bad
#define SHOW(A) cmp(#A, "x", ((A), true))
#define TWICE(A) (cmp(#A, "x", ((A), true)) && cmp(#A, "y", ((A), true)))
#define ASSERT(X) ((X) ? (void)0 : (void)cmp(#X, __PRETTY_FUNCTION__, false))
struct Test { virtual void TestBody() = 0; };
#define TEST_F(S, N) struct S##_##N : S { void TestBody() override; }; void S##_##N::TestBody()
'''
LOC='''#pragma once
namespace old { namespace diag { enum { err_a = 3, err_b = 4 }; } struct Loc { int v = 3; explicit Loc(int x) : v(x) {} Loc() = default; bool operator==(const Loc& o) const { return v == o.v; } }; inline Loc make(int v) { return Loc(v); } }
'''
HEAD='''#include "dep/dep.h"
#include "loc.h"
int bad = 0; __attribute__((noinline)) void f0() { sink = "0"; } __attribute__((noinline)) void f1() { sink = "1"; } const char* volatile sink;
void f0(); void f1(); struct Fix : Test { int q = 3; };
%s
'''
UND='''namespace old { __attribute__((noinline)) int keep(const Loc& l) { return l.v; } }
template <class L> constexpr int one(L) { return 1; }
int und() { char a[([] { struct L { }; return one(L{}); }())]; return sizeof a - 1; }
'''
PRN='''#include <type_traits>
#include <utility>
namespace neu { struct O { int n = 0; O& operator<<(int) { ++n; return *this; } O& operator<<(const char*) { ++n; return *this; } };
template <class OS, class T> std::enable_if_t<!std::is_reference_v<OS> && std::is_base_of_v<O, OS>, OS&&> operator<<(OS&& os, const T& v) { os << v; return static_cast<OS&&>(os); } }
namespace g { struct OS { int n = 0; };
template <class T, class = void> struct Switch { static int print(const T&) { return 1; } };
template <class T> struct Switch<T, decltype((void)(std::declval<neu::O&>() << std::declval<const T&>()))> { static int print(const T& t) { neu::O o; o << t; return 1; } };
struct P { template <class T, class = decltype((void)(std::declval<OS&>() << std::declval<const T&>()))> static int put(const T&, int) { return 1; } template <class T> static int put(const T& t, long) { return Switch<T>::print(t); } };
template <class T> int show(const T& t) { return P::put(t, 0); } }
#define PEXPECT(A, B) if (cmp(#A, #B, (A) == (B))) ; else bad += g::show(A) + g::show(B)
namespace old { struct D { int n = 0; }; inline const D& operator<<(const D& d, const char*) { return d; } }
'''
PRN=PRN.replace("(const D& d, const char*) { return d; } }", "(const D& d, const char*) { return d; } template <class X> struct W { }; template <class X> std::enable_if_t<(sizeof(X) > 0), const D&> operator<<(const D& d, const W<X>&) { return d; } template <class X> std::enable_if_t<std::is_same_v<X, D>, const X&> operator<<(const X& d, int) { return d; } }")

ENUM='#include <type_traits>\n#define NAME(A) act(#A, ((A), true))\ntemplate <bool, class T = void> struct En {}; template <class T> struct En<true, T> { using type = T; };\ntemplate <class A, class B, typename En<!std::is_pointer_v<A> || !std::is_pointer_v<B>>::type * = nullptr> __attribute__((noinline)) bool eq(const char* a, const char* b, const A& x, const B& y) { return cmp(a, b, x == (A)y); }\n#define EEXPECT(A, B) if (eq(#A, #B, A, B)) ; else ++bad\n'
SAD='#define NAME(A) act(#A, ((A), true))\n'+PRN+'''template <class T, class = void> struct S { static const int v = 0; };
template <class T> struct S<T *, decltype((void)(std::declval<neu::O&>() << std::declval<int>()))> { static const int v = 7; friend int adl(S &) { return sizeof(T); } template <class U> static int g(U) { return S<U *>::v; } };
'''
UNP='{ if (false) (void)NAME(old::Loc()); auto h = [] { struct Q *p = nullptr; return !NAME(old::Loc()) + (p != nullptr); }; return h() + '
SAD+='static inline int first(const char* a, bool ok) { return ok && a[0] == 111; }\n#define FIRST(A) first(#A, ((A), true))\n'
POL={'unnamed_name_stays':'stay old::diag::ev\n','unnamed_closure_stays':'stay old::diag::cl\n'}
C={
'cached_match': PRN+'''int q1() { return g::Switch<int>::print(1) - 1; }
void f() { EXPECT(old::Loc(1), old::make(1)); bad += g::Switch<int>::print(2) - 1; }
int main() { f(); return q1() + bad; }''',
'cached_match_wrong': SAD+'int q1() { return g::Switch<int>::print(1) - 1; }\nint f() '+UNP+'g::Switch<int>::print(2) - 1; }\nint main() { return f() + q1() + bad; }',
'adl_cached': SAD+'int q1() { return sizeof(S<old::Loc *>); }\nint k2(S<old::Loc *> &s) { return adl(s); }\nint k3(S<old::Loc *> &s) '+UNP+'adl(s); }\nint main() { S<old::Loc *> s; return k2(s) - k3(s) + bad; }',
'adl_first': SAD+'int k2(S<old::Loc *> &s) { return adl(s); }\nint k3(S<old::Loc *> &s) '+UNP+'adl(s); }\nint main() { S<old::Loc *> s; return k2(s) - k3(s) + bad; }',
'member_cached': SAD+'int q1() { return S<old::Loc *>::g(old::Loc(1)); }\nint k2() '+UNP+'S<old::Loc *>::g(old::Loc(2)); }\nint main() { return q1() - k2() + bad; }',
'explicit_cached': SAD+'int q1() { return sizeof(S<old::Loc *>); }\ntemplate struct S<old::Loc *>;\nint k2() '+UNP+'S<old::Loc *>::v; }\nint main() { return q1() - 1 + k2() - 7 + bad; }',
'unnamed_enum': ENUM+'''void f() { EEXPECT(old::diag::err_a, 3); }
int main() { f(); return bad; }''',
'unnamed_dep': '#include "dep/kept.h"\n'+ENUM+'''void f() { EEXPECT(old::diag::err_a, 3); EEXPECT(old::diag::kept, 9); }
int main() { f(); return bad; }''',
'unnamed_dep_first': '#include "dep/kept.h"\n'+ENUM+'''void f() { EEXPECT(old::diag::kept, 9); EEXPECT(old::diag::err_a, 3); }
int main() { f(); return bad; }''',
'unnamed_dep_other_space': '#include "dep/kept2.h"\n'+ENUM+'''void f() { EEXPECT(old::diag2::kept, 9); EEXPECT(old::diag::err_a, 3); }
int main() { f(); return bad; }''',
'unnamed_name_stays': 'namespace old { namespace diag { int ev = 1; } }\n'+ENUM+'''int g() { return old::diag::ev; }
void f() { EEXPECT(old::diag::err_a, 3); }
int main() { f(); return bad + g() - 1; }''',
'unnamed_closure_stays': 'namespace old { namespace diag { static const auto cl = [](auto x) { return x + 1; }; } }\n'+ENUM+'''template <class F, typename En<!std::is_pointer_v<F>>::type * = nullptr> __attribute__((noinline)) int with(F f) { return f(0); }
int k() { return with(old::diag::cl); }
void f() { EEXPECT(old::diag::err_a, 3); }
int main() { f(); return bad + k() - 1; }''',
'adl_changed_g': SAD+'S<old::Loc *> s;\nint k2() { return adl(s); }\nint k3() { (void)cmp("", "", true); return adl(s) + FIRST(old::Loc()); }\nint main() { return k3() - k2() - 1 + bad; }',
'adl_changed': SAD+'int k2(S<old::Loc *> &s) { return adl(s); }\nint k3(S<old::Loc *> &s) { (void)cmp("", "", true); return adl(s) + FIRST(old::Loc()); }\nint main() { S<old::Loc *> s; return k3(s) - k2(s) - 1 + bad; }',
'adl_right_g': SAD+'#define SOME(A) cmp(#A, "x", ((A), true))\n'+'S<old::Loc *> s;\nint k2() { return adl(s); }\nint k3() { (void)SOME(old::Loc()); return adl(s); }\nint main() { return k3() - k2() + bad; }',
'adl_right': SAD+'int k2(S<old::Loc *> &s) { return adl(s); }\nint k3(S<old::Loc *> &s) { (void)cmp("", "", true); return adl(s); }\nint main() { S<old::Loc *> s; return k3(s) - k2(s) + bad; }',
'unnamed_lambda': 'namespace old { namespace diag { static const auto cl = [](auto x) { return x + 1; }; } }\n'+ENUM+'''void f() { EEXPECT(old::diag::err_a, old::diag::cl(2)); EEXPECT(old::diag::err_b, 4); }
int main() { f(); return bad; }''',
'unnamed_lambda_beside': 'namespace old { namespace diag { static const auto cl = [](auto x) { return x + 1; }; extern enum { kept = 9 } ev; } }\n'+ENUM+'''void f() { EEXPECT(old::diag::err_a, old::diag::cl(2)); }
int main() { f(); return bad; }''',
'printer': PRN+'''void f() { PEXPECT(old::Loc(1), old::make(1)); PEXPECT(old::diag::err_a, 3); PEXPECT(1u, 1u); }
int main() { f(); return bad; }''',
'printer_shift': PRN+'''void f() { old::D() << "file" << "error"; PEXPECT(old::Loc(1), old::make(1)); }
int main() { f(); return bad; }''',
'printer_text_in_template': PRN+'''template <class T> int pr(const T& t) { auto h = [] { if (false) (void)NAME(old::Loc()); return 0; }; struct Q *p = nullptr; old::D() << "file"; return h() + !NAME(old::Loc()) + (p != nullptr) + 0 * g::show(t); }
int main() { return pr(old::Loc(1)) + bad; }''',
'printer_second_use': PRN+'''int f() { old::D() << "file"; if (false) (void)NAME(old::Loc()); auto h = [] { struct Q *p = nullptr; return !NAME(old::Loc()) + (p != nullptr); }; g::show(old::Loc(1)); return h(); }
int main() { return f() + bad; }''',
# right programs
'gtest': '''namespace { TEST_F(Fix, a) { EXPECT(old::diag::err_a, q); EXPECT(old::Loc(1), old::make(1)); } }
int main() { Fix_a t; t.TestBody(); return bad; }''',
'gtest_undecided_inside': '''template <class L> constexpr int two(L) { return 2; }
namespace { TEST_F(Fix, a) { char z[([] { struct L { }; return two(L{}); }())]; EXPECT(old::diag::err_a, q + (int)sizeof z - 2); } }
int main() { Fix_a t; t.TestBody(); return bad; }''',
'lambda': '''void f() { EXPECT(old::Loc(1), old::make(1)); auto g = [&](int x) { EXPECT(old::Loc(2), old::make(x)); }; g(2); }
int main() { f(); return bad; }''',
'lambda_generic': '''void f() { EXPECT(old::Loc(1), old::make(1)); auto g = [&](auto x) { EXPECT(old::Loc(2), old::make(x)); }; g(2); }
int main() { f(); return bad; }''',
'discarded': '''void f() { if constexpr (sizeof(int) == 1) { EXPECT(old::Loc(1), old::make(1)); } EXPECT(old::Loc(2), old::make(2)); if (false) EXPECT(old::Loc(2), old::make(2)); (void)sizeof(SHOW(old::Loc(9))); }
int main() { f(); return bad; }''',
'twice_expanded': '''void f() { (void)TWICE(old::Loc(1)); }
int main() { f(); return bad; }''',
'same_text_twice': '''void f() { EXPECT(old::Loc(1), old::make(1)); EXPECT(old::Loc(1), old::make(1)); }
int main() { f(); return bad; }''',
'constructor': '''struct V { V() {} }; struct K : virtual V { K() { EXPECT(old::Loc(1), old::make(1)); } ~K() { EXPECT(old::Loc(1), old::make(1)); } };
int main() { { K k; } return bad; }''',
'virtual_destructor': '''struct K { K(); virtual ~K(); }; K::K() { EXPECT(old::Loc(1), old::make(1)); } K::~K() { EXPECT(old::Loc(2), old::make(2)); }
int main() { K* k = new K; delete k; return bad; }''',
'loop': '''void f() { for (int i = 0; i < 3; ++i) EXPECT(old::Loc(i), old::make(i)); }
int main() { f(); return bad; }''',
'inlined': '''static void f(int i) { EXPECT(old::Loc(i), old::make(i)); } void g() { f(1); f(2); }
int main() { g(); return bad; }''',
'unrolled': '''template <int N> struct A { int v[N]; }; static inline void f(int i) { EXPECT(old::Loc(i), old::make(i)); }
void g(const int (&a)[3]) { for (int i : a) f(i); } int main() { g({1, 2, 3}); f(7); return bad; }''',
'two_branches': '''void g(int n) { if (n == 1) { EXPECT(old::Loc(n), old::make(n)); f0(); } else { EXPECT(old::Loc(n), old::make(n)); f1(); } }
int main() { g(1); g(2); return bad; }''',
'dead': '''static bool off() { return false; } void g(int n) { if (off()) EXPECT(old::Loc(n), old::make(n)); EXPECT(old::Loc(n + 1), old::make(n + 1)); }
int main() { g(1); return bad; }''',
'moved_inline': '''namespace old { inline int in(Loc a) { EXPECT(old::Loc(6), a); return a.v; } struct O { O() { EXPECT(old::Loc(8), Loc(8)); } ~O() { EXPECT(old::Loc(9), Loc(9)); } }; }
int main() { old::O o; old::O p; return bad + old::in(old::Loc(6)) - 6; }''',
'always_inline': '''__attribute__((always_inline)) inline void f(int i) { EXPECT(old::Loc(i), old::make(i)); }
int main() { f(1); return bad; }''',
'optimize_macro': '''void g() {
#ifdef __OPTIMIZE__
EXPECT(old::Loc(1), old::make(1));
#else
EXPECT(old::Loc(2), old::make(2));
#endif
}
int main() { g(); return bad; }''',
'tail': '''void g(int n) { switch (n) { case 0: f0(); break; case 1: f1(); break; case 2: f0(); f1(); break; case 3: f1(); f0(); break; default: return; } EXPECT(old::Loc(n), old::make(n)); }
int main() { g(1); g(2); g(3); return bad; }''',
'template': '''template <class T> void f(T i) { EXPECT(old::Loc(i), old::make(i)); }
int main() { f(1); f('a'); f(2L); return bad; }''',
'class_template': '''template <class T> struct B { void f(const T& i) const { EXPECT(old::Loc(i), old::make(i)); } };
int main() { B<int>().f(1); B<const char>().f('a'); return bad; }''',
'moved_function': '''namespace old { struct P { int v = 1; void m(const Loc& l, const char*, unsigned long) const { EXPECT(old::Loc(3), l); } }; inline void h(const P& p) { EXPECT(old::Loc(3), old::make(3)); p.m(Loc(), "", 1); } }
int main() { old::h(old::P()); return bad; }''',
'local_static': '''bool f() { static bool b = SHOW(old::Loc(1)); static const char* t = "x"; return b && t; }
int main() { return !f() + bad; }''',
'assert': '''namespace old { inline void h(const Loc& l) { ASSERT(l.v == 3); } template <class T> void k(const T& l) { ASSERT(l.v == 3); } }
void f(const old::Loc& l) { ASSERT(l.v == 3); }
int main() { old::h(old::Loc()); old::k(old::Loc()); f(old::Loc()); return bad; }''',
'overloads': '''void f(char*) { EXPECT(old::Loc(1), old::make(1)); } void f(const char*) { EXPECT(old::Loc(1), old::make(1)); }
int main() { char c = 0; f(&c); f("x"); return bad; }''',
'main_text': '''int main() { EXPECT(old::Loc(1), old::make(1)); auto l = [](int x) { EXPECT(old::Loc(2), old::make(x)); }; l(2); static bool b = SHOW(old::Loc(3)); return bad + !b; }''',
'c_linkage': '''extern "C" int c_one(int i) { EXPECT(old::Loc(i), old::make(i)); return 0; }
int main() { return c_one(1) + bad; }''',
'ns_binding': '''namespace old { struct Pt { int a = 1, b = 2; }; inline Pt point() { return Pt(); } auto [x, y] = point(); }
int main() { return old::x + old::y - 3 + 0 * old::Loc().v; }''',
# limits
'start_up': '''bool st = SHOW(old::Loc(1));
int main() { return !st + bad; }''',
'start_up_lambda': '''bool st = [] { return SHOW(old::Loc(1)); }();
int main() { return !st + bad; }''',
'constant': '''#define TEXT(A) #A
extern const char tx[]; const char tx[] = TEXT(old::Loc(1)); const char* const px = TEXT(old::Loc(2));
int main() { return tx[0] == px[0] ? 0 : 1; }''',
# wrong twins
'two_functions': '''inline int f(old::Loc) { return 1; }
int g() { struct Q *p = nullptr; return !act("o", true) + (p != nullptr) + !NAME(old::Loc()); }
int main() { return !NAME(old::Loc()) + g() + bad; }''',
'lambda_unproved': '''template <class L> constexpr int two(L) { return 2; }
int g() { EXPECT(old::Loc(1), old::make(1)); auto h = [] { struct Q *p = nullptr; return !NAME(old::Loc()) + (p != nullptr); }; return h(); }
int main() { return g() + bad; }''',
'encloser_unproved': '''int g() { struct Q *p = nullptr; auto h = [](int x) { EXPECT(old::Loc(1), old::make(x)); return 0; }; return h(1) + !NAME(old::Loc()) + (p != nullptr); }
int main() { return g() + bad; }''',
'same_text_local_class': '''int g() { if (false) (void)NAME(old::Loc()); struct L { static int m() { struct Q *p = nullptr; return !NAME(old::Loc()) + (p != nullptr); } }; return L::m(); }
int main() { return g() + bad; }''',
'c_linkage_unproved': '''int c_two(long) { if (false) (void)NAME(old::Loc()); return 0; }
extern "C" int c_two(int i) { struct Q *p = nullptr; return !NAME(old::Loc()) + (p != nullptr) + i; }
int main() { return c_two(0) + c_two(0L) + bad; }''',
'same_text_generic': '''int g() { if (false) (void)NAME(old::Loc()); auto h = [](auto x) { struct Q *p = nullptr; return !NAME(old::Loc()) + (p != nullptr) + x; }; return h(0); }
int main() { return g() + bad; }''',
'same_text_lambda': '''int g() { if constexpr (sizeof(int) == 1) (void)NAME(old::Loc()); auto h = [] { struct Q *p = nullptr; return !NAME(old::Loc()) + (p != nullptr); }; return h(); }
int main() { return g() + bad; }''',
'same_text_member_template': '''struct K { template <class T> static int m(T x) { struct Q *p = nullptr; return !NAME(old::Loc()) + (p != nullptr) + x; } };
int g() { if (false) (void)NAME(old::Loc()); return K::m(0); }
int main() { return g() + bad; }''',
}
for k in('printer_text_in_template','printer_second_use','two_functions','lambda_unproved','encloser_unproved','same_text_local_class','c_linkage_unproved','same_text_generic','same_text_lambda','same_text_member_template'): C[k]='#define NAME(A) act(#A, ((A), true))\n'+C[k]
CC=[('clang++-19','-O0'),('clang++-19','-O3'),('g++-13','-O2')]
def val(d,cc,std,o):
    x=d.rstrip('/')+'.x'; p=subprocess.run([cc,'-std='+std,o,'-w','-I'+d,d+'/m.cpp','-o',x],capture_output=True,text=True)
    return subprocess.run([x]).returncode if p.returncode==0 else 'NC '+p.stderr[:200]
def run(j):
    n,und,(cc,o)=j; std='c++20'; d=f'{W}/{n}-{"u" if und else "p"}-{cc}{o}'; shutil.rmtree(d,ignore_errors=True); r=d+'/s'; os.makedirs(r+'/dep')
    open(r+'/dep/dep.h','w').write(DEP); open(r+'/loc.h','w').write(LOC); [open(r+'/dep/'+a+'.h','w').write('#pragma once\nnamespace old { namespace '+b+' { extern enum { kept = 9 } ev; } }\n') for a,b in(('kept','diag'),('kept2','diag2'))]; open(d+'/pol','w').write(POL.get(n,'')); open(r+'/m.cpp','w').write(HEAD%(C[n]+'\n'+(UND if und else '')))
    json.dump([dict(directory=r,file='m.cpp',arguments=[cc,'-std='+std,o,'-I'+r,'-c','m.cpp'])],open(d+'/db','w'))
    p=subprocess.run([B,'migrate','run','--db',d+'/db','--from','old','--to','neu','--owned',r+'/m.cpp','--owned',r+'/loc.h','--readonly',r+'/dep','--closed-world','--placement-assumptions','--store',d+'/st','-j','1','--patch',d+'/p','--summary',d+'/q','--relative-to',r,'--judged-control','--judge-rounds','20']+(['--policy',d+'/pol'] if n in POL else []),capture_output=True,text=True,env=dict(env,SLIP_TRIAL_ROWS=d+'/rows'))
    open(d+'/out','w').write(p.stdout+p.stderr); old=val(r,cc,std,o); new='nothing'
    if os.path.exists(d+'/p') and os.path.getsize(d+'/p'): shutil.copytree(r,d+'/i'); subprocess.run(['patch','-s','-p0','-i',d+'/p'],cwd=d+'/i'); new=val(d+'/i',cc,std,o)
    rows=[json.loads(l) for l in open(d+'/rows')] if os.path.exists(d+'/rows') else []
    t=[x for x in rows if 'changed_texts' in x][:1]; ts=[(x['function'][-40:],x['before'][:34],x['emitted'],x['accepted'],x['doubt'] or '','' if x['proven'] else 'UNPROVEN') for y in t for x in y['changed_texts']]
    held=[x['held'][:150] for x in rows if 'held' in x and isinstance(x['held'],str)][:1]
    return n,und,cc+o,old,new,ts,held,p.returncode
J=[(n,u,c) for n in C if not want or n in want for u in(0,1) for c in CC]
with ThreadPoolExecutor(8) as ex:
    for n,u,c,old,new,ts,held,rc in ex.map(run,J):
        print(f'## {n} | {"undecided" if u else "plain"} | {c} | {old} -> {new}'+('' if rc==0 else f' rc {rc}')); 
        for t in ts: print('     ',*t)
        if held and new=='nothing': print('      held:',held[0])
