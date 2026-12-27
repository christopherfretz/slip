# every way a local class's destructor (defaulted, no written spec) is used: does Clang need the specification, does the front end resolve it?
import subprocess,sys
H='#include <initializer_list>\n#include <new>\nusing size_t = decltype(sizeof 0);\ntemplate<class T> struct X { static constexpr bool v = T::nothing; };\ntemplate<class T> struct Z { Z() { } Z(const Z&) { } ~Z() noexcept(X<T>::v) { } };\ntemplate<class T> void sink(T&&);\ntemplate<class T> T&& dv();\n'
L='struct L { Z<int> z; L() { } L(int) { } L(const L&) { } ~L() = default; };'
U={'object':'L l;','static_object':'static L l;','thread_local':'thread_local L l;','temporary':'L();','ref_bind':'const L& r = L(); (void)r;','array':'L a[2];','new':'L* p = new L; (void)p;','new_array':'L* p = new L[2]; (void)p;','delete':'L* p = nullptr; delete p;','delete_array':'L* p = nullptr; delete[] p;','explicit':'L* p = nullptr; p->~L();',
'throw':'throw L();','catch_val':'try { } catch (L l) { }','byval_arg':'struct Q { static void t(L) { } }; Q::t(L());','byval_param_only':'struct Q { static void t(L) { } };','byval_decl':'void t(L);','ret':'auto f = []() -> L { return L(); };','member_of':'struct M { L l; }; M m;','base_of':'struct M : L { }; M m;','member_unused':'struct M { L l; };','init_list':'std::initializer_list<L> i = { L() };','capture':'L l; auto f = [l] { }; (void)f;','union_member':'union W { L l; W() { } ~W() { } }; W w;','noexcept_op':'return noexcept(dv<L>().~L());','is_nothrow':'return __is_nothrow_destructible(L);','is_destr':'return __is_destructible(L);','is_triv':'return __is_trivially_destructible(L);','is_nothrow_ctor':'return __is_nothrow_constructible(L);','noexcept_ctor':'return noexcept(L());','sizeof_expr':'return sizeof(L());','decltype_expr':'using A = decltype(L()); A* a = nullptr; (void)a;','decltype_dtor':'using A = decltype(dv<L>().~L()); A* a(); (void)a;','aggregate_init':'struct M { L l; int i; }; M m{ L(), 1 };','cond':'bool b = true; (void)(b ? L() : L());','structured':'struct M { L a; int b; }; M m; auto& [x, y] = m;','lambda_body':'auto f = [] { L l; }; (void)f;','requires_':'return requires (L l) { l.~L(); };','placement_new':'alignas(L) char b[sizeof(L)]; new (b) L;','derived_dtor_written':'struct M : L { ~M() { } };','member_dtor_written':'struct M { L l; ~M() { } };','member_dtor_def_used':'struct M { L l; ~M() = default; }; M m;','member_ctor_written':'struct M { L l; M() { } };','goto_scope':'{ L l; goto e; } e:;','for_range':'L a[1]; for (L x : a) { }'}
def cl(t,std='c++20'):
    p=subprocess.run(['clang++-19','-std='+std,'-fsyntax-only','-w','-x','c++','-'],input=t,capture_output=True,text=True)
    return 'needed' if 'nothing' in p.stderr else ('unneeded' if not p.returncode else 'ERR '+p.stderr[:120])
def ki(t):
    p=subprocess.run(['$BUILD/616-scratch/ex/k.sh'],input=t,capture_output=True,text=True).stdout.strip()
    return 'needed' if 'cannot be used prior' in p else 'left-deferred' if 'deferred_exception' in p else p[:160]
def gc(t):
    p=subprocess.run(['g++','-std=c++20','-fsyntax-only','-w','-x','c++','-'],input=t,capture_output=True,text=True)
    return 'needed' if 'nothing' in p.stderr else ('unneeded' if not p.returncode else 'ERR '+p.stderr[:120])
from concurrent.futures import ThreadPoolExecutor
def one(n):
    a=H+'int g() { '+L+' '+U[n]+' return 0; }\n'
    b=H.replace('T::nothing','T::nothing')+'template<class T> int h(T) { '+L.replace('Z<int>','Z<T>')+' '+U[n]+' return 0; }\nint g() { return h(1); }\n'
    x=(cl(a),gc(a),ki(a)); y=(cl(b),gc(b),ki(b))
    f=lambda c,g,k: '' if (c=='needed')==(k=='needed') else '   <<<<'
    return f'{n:22} plain: clang {x[0]:9} gcc {x[1]:9} kiln {x[2]}{f(*x)}\n{"":22} tmpl:  clang {y[0]:9} gcc {y[1]:9} kiln {y[2]}{f(*y)}'
with ThreadPoolExecutor(6) as e:
    for r in e.map(one,U): print(r)
