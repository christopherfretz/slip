import runpy, os
B = runpy.run_path('$BUILD/changed-scratch/att/programs.py')
MAIN = B['MAIN']; run = B['run']
W = '#pragma once\n%snamespace other { struct W { int w = 1; constexpr W() {} constexpr W(int x) : w(x) {} }; enum E { e = 11 }; %s}\n'
FIVE = 'template <class T> constexpr int operator%(W, T) { return 5; } '
CH = 'template <class T> constexpr char operator%(W, T) noexcept { return 5; } '
EL = 'inline constexpr int operator%(other::W, int) { return 11; }\n'
CALL = 'pick(other::W())'
F = {}
def f(n, t, call=CALL, other=FIVE, lost=EL, inc='', units=None, own=None, after=()): F[n] = (t, call, other, lost, inc, units or {}, own or '', after)
S = '(sizeof(%s) == 4 ? 11 : 5)'
f('decltype', 'template <class T> int pick(T t) { using R = decltype(t % 1); return sizeof(R) == 4 ? 11 : 5; }\n', other=CH)
f('deftarg', 'template <class T, int N = (sizeof(T() % 1) == 4 ? 11 : 5)> int pick(T) { return N; }\n', other=CH)
f('deftype', 'template <class T, class R = decltype(T() % 1)> int pick(T) { return sizeof(R) == 4 ? 11 : 5; }\n', other=CH)
f('constexprv', 'template <class T> struct C { static constexpr int v = T() % 1; };\n', 'C<other::W>::v')
f('enumv', 'template <class T> struct C { enum { v = T() % 1 }; };\n', '(int)C<other::W>::v')
f('nttp', 'template <int N> struct K { static int k() { return N; } };\ntemplate <class T> int pick(T) { return K<T() % 1>::k(); }\n')
f('bound', 'template <class T> struct C { char a[T() % 1]; };\n', '(int)sizeof(C<other::W>)')
f('alias', 'template <class T> using R = decltype(T() % 1);\ntemplate <class T> int pick(T) { return sizeof(R<T>) == 4 ? 11 : 5; }\n', other=CH)
f('aliasuse', 'template <class T> using R = decltype(T() % 1);\n', '(sizeof(R<other::W>) == 4 ? 11 : 5)', other=CH)
f('vartempl', 'template <class T> constexpr int V = T() % 1;\n', 'V<other::W>')
f('varinline', 'template <class T> inline int V = T() % 1;\n', 'V<other::W>')
f('lambda', 'template <class T> int pick(T t) { return [&] { return t % 1; }(); }\n')
f('genlambda', 'template <class T> int pick(T t) { return [](auto x) { return x % 1; }(t); }\n')
f('genlambda_plain', 'inline int pick(other::W t) { return [](auto x) { return x % 1; }(t); }\n')
f('genlambda_var', 'inline constexpr auto pick = [](auto x) { return x % 1; };\n')
f('outofline', 'template <class T> struct M { int f(T t); };\ntemplate <class T> int M<T>::f(T t) { return t % 1; }\n', 'M<other::W>().f(other::W())')
f('memtempl', 'template <class T> struct M { template <class U> int f(T t, U u); };\ntemplate <class T> template <class U> int M<T>::f(T t, U u) { return t % u; }\n', 'M<other::W>().f(other::W(), 1)')
f('friend', 'template <class T> struct Fr { friend int ff(Fr, T t) { return t % 1; } };\n', 'ff(Fr<other::W>(), other::W())')
f('fold', 'template <class... T> int pick(T... t) { return (t % ... % 1); }\n')
f('rewritten', 'template <class T> int pick(T t) { return t != 1 ? 11 : 5; }\n', other='template <class T> constexpr bool operator!=(W, T) { return false; } ', lost='inline constexpr bool operator==(other::W, int) { return false; }\n')
f('spaceship', 'template <class T> int pick(T t) { return t < 1L ? 11 : 5; }\n', inc='#include <compare>\n', other='template <class T> constexpr bool operator<(W, T) { return false; } ', lost='inline constexpr std::strong_ordering operator<=>(other::W, long) { return std::strong_ordering::less; }\n')
f('rank', "template <class T> int pick(T t) { return t % 'a'; }\n", other='constexpr int operator%(W, long) { return 5; } ')
f('userconv', 'struct Num { int n; constexpr Num(int x) : n(x) {} };\ntemplate <class T> int pick(T t) { return t % 1; }\n', other='struct N2 { constexpr N2(long) {} }; constexpr int operator%(W, N2) { return 5; } ')
f('nondep', 'template <class T> int pick(T) { return other::W() % 1; }\n')
f('nondep_unused', 'template <class T> int pick(T) { return other::W() % 1; }\n', '3')
f('nondep_call', 'template <class T> int pick(T) { return q(other::W()); }\n', other='template <class T> int q(T) { return 5; } ', lost='inline int q(other::W) { return 11; }\n')
f('depcall', 'template <class T> int pick(T t) { return q(t); }\n', other='template <class T> int q(T) { return 5; } ', lost='inline int q(other::W) { return 11; }\n')
f('defarg', 'template <class T> int pick(T t, int r = T() % 1) { return r; }\n')
f('defarg_mem', 'template <class T> struct M { int f(int r = T() % 1) { return r; } };\n', 'M<other::W>().f()')
f('noexceptspec', 'template <class T> void g(T t) noexcept(noexcept(t % 1)) {}\n', '(noexcept(g(*(other::W *)8)) ? 5 : 11)', other=CH)
f('noexcept_mem', 'template <class T> struct M { void g(T t) noexcept(noexcept(t % 1)) {} };\n', '(noexcept(((M<other::W> *)8)->g(*(other::W *)8)) ? 5 : 11)', other=CH)
f('trailing', 'template <class T> auto pick(T t) { return t % 1; }\n', '(sizeof(pick(other::W())) == 4 ? 11 : 5)', other=CH)
f('trailing2', 'template <class T> auto pick(T t) -> decltype(t % 1) { return t % 1; }\n', '(sizeof(pick(other::W())) == 4 ? 11 : 5)', other=CH)
f('requires_clause', 'template <class T> requires requires(T t) { t % 1; } int pick(T) { return 11; }\ntemplate <class T> int pick(T) { return 5; }\n', other='')
f('requires_type', 'template <class A, class B> inline constexpr bool sm = false;\ntemplate <class A> inline constexpr bool sm<A, A> = true;\ntemplate <class T> concept IntMod = requires(T t) { requires sm<decltype(t % 1), int>; };\ntemplate <class T> int pick(T) { return IntMod<T> ? 11 : 5; }\n', other=CH)
f('concept_auto', 'template <class T> concept Mod = requires(T t) { t % 1; };\ninline int pick(Mod auto) { return 11; }\ninline int pick(...) { return 5; }\n', other='')
f('concept_static', 'template <class T> concept Mod = requires(T t) { t % 1; };\n', '(Mod<other::W> ? 11 : 5)', other='')
f('concept_mem', 'template <class T> struct M { int f() requires requires(T t) { t % 1; } { return 11; } int f() { return 5; } };\n', 'M<other::W>().f()', other='')
f('ifconstexpr', 'template <class T> int pick(T t) { if constexpr (T() % 1 == 11) return 11; else return 5; }\n')
f('ctad', 'template <class T> struct G { T a; template <class U> G(U) : a() {} };\ntemplate <class U> G(U) -> G<decltype(U() % 1)>;\n', '(sizeof(G(other::W())) == 4 ? 11 : 5)', other=CH)
f('nsdmi', 'template <class T> struct M { int m = T() % 1; };\n', 'M<other::W>().m')
f('ctorinit', 'template <class T> struct M { int m; M() : m(T() % 1) {} };\n', 'M<other::W>().m')
f('staticmem', 'template <class T> struct M { static int v; };\ntemplate <class T> int M<T>::v = T() % 1;\n', 'M<other::W>::v')
f('baseclause', 'template <int N> struct K { static int k() { return N; } };\ntemplate <class T> struct M : K<T() % 1> {};\n', 'M<other::W>::k()')
f('builtin_enum', 'template <class T> int pick(T t) { return t % 6; }\n', 'pick(other::e)', other='', lost='inline int operator%(other::E, int) { return 11; }\n')
f('comma', 'template <class T> int pick(T t) { return (t, 5); }\n', other='', lost='inline int operator,(other::W, int) { return 11; }\n')
f('addrof', 'template <class T> int pick(T t) { return sizeof(&t) == 4 ? 11 : 5; }\n', other='', lost='inline int operator&(other::W &) { return 11; }\n')
f('addrof_const', 'template <class T> int pick(T t) { return sizeof(&t) == 4 ? 11 : 5; }\n', other='', lost='inline int operator&(const other::W &) { return 11; }\n')
f('logic', 'template <class T> int pick(T t) { return (t && 1) ? 11 : 5; }\n', other='template <class T> constexpr bool operator&&(W, T) { return false; } ', lost='inline bool operator&&(other::W, int) { return true; }\n')
f('compound', 'template <class T> int pick(T t) { t += 1; return t.w; }\n', other='template <class T> W &operator+=(W &a, T) { a.w = 5; return a; } ', lost='inline other::W &operator+=(other::W &a, int) { a.w = 11; return a; }\n')
f('arrowstar', 'template <class T> int pick(T t) { return t->*1; }\n', other='template <class T> int operator->*(W, T) { return 5; } ', lost='inline int operator->*(other::W, int) { return 11; }\n')
EQ5 = 'template <class T> constexpr bool operator==(const W &, const T &) { return false; } '
EQ11 = 'inline constexpr bool operator==(const other::W &, const other::W &) { return true; }\n'
f('defeq', 'template <class T> struct D { T t; friend bool operator==(const D &, const D &) = default; };\n', '(D<other::W>() == D<other::W>() ? 11 : 5)', other=EQ5, lost=EQ11)
f('defeq_mem', 'template <class T> struct D { T t; bool operator==(const D &) const = default; };\n', '(D<other::W>() == D<other::W>() ? 11 : 5)', other=EQ5, lost=EQ11)
f('defeq_neq', 'template <class T> struct D { T t; bool operator==(const D &) const = default; };\n', '(D<other::W>() != D<other::W>() ? 5 : 11)', other=EQ5, lost=EQ11)
f('defeq_plain', 'struct D { other::W t; bool operator==(const D &) const = default; };\n', '(D() == D() ? 11 : 5)', other=EQ5, lost=EQ11)
f('defeq_del', 'template <class T> struct D { T t; bool operator==(const D &) const = default; };\ntemplate <class T> auto can(const T &t, int) -> decltype(t == t, 0) { return 11; }\ntemplate <class T> int can(const T &, long) { return 5; }\n', 'can(D<other::W>(), 0)', other='', lost=EQ11)
f('defss', 'template <class T> struct D { T t; auto operator<=>(const D &) const = default; };\n', '(D<other::W>() < D<other::W>() ? 11 : 5)', inc='#include <compare>\n',
  other='template <class T> constexpr std::strong_ordering operator<=>(const W &, const T &) { return std::strong_ordering::equal; } template <class T> constexpr bool operator==(const W &, const T &) { return true; } ',
  lost='inline constexpr std::strong_ordering operator<=>(const other::W &, const other::W &) { return std::strong_ordering::less; }\n')
f('explinst', 'template <class T> int pick(T t) { return t % 1; }\nextern template int pick<other::W>(other::W);\n',
  units={'w.cpp': '#include "own.h"\ntemplate int legacy::pick<other::W>(other::W);\n'})
f('explinst_only', 'template <class T> struct M { int f(T t) { return t % 1; } };\nint far();\n', 'far()',
  units={'w.cpp': '#include "own.h"\ntemplate struct legacy::M<other::W>;\nnamespace legacy {\nint far() { return M<other::W>().f(other::W()); }\n}\n'})
f('ro_unit', 'template <class T> int pick(T t) { return t % 1; }\n', 'far()',
  units={'dep/w.cpp': '#include "../own.h"\nint far() { return legacy::pick(other::W()); }\n'}, own='int far();\n')
f('localusing', 'template <class T> int pick(T t) { using other::operator%; return t % 1; }\n')
f('nestedns', 'namespace in {\ntemplate <class T> int pick(T t) { return t % 1; }\n}\n', 'in::pick(other::W())')
f('hidden', 'namespace in {\nstruct Z {};\ntemplate <class T> int pick(T t) { return t % 1; }\ninline int operator%(Z, Z) { return 0; }\n}\n', 'in::pick(other::W())')
f('subst_chain', 'template <class T> auto h(T t) -> decltype(t % 1);\ntemplate <class T> int pick(T t) { return sizeof(h(t)) == 4 ? 11 : 5; }\n', other=CH)
f('spec_same', 'template <class T> int pick(T t) { return t % 1; }\ntemplate <> inline int pick(other::W) { return 11; }\n')
P = {}
for n, (t, call, other, lost, inc, units, own, after) in F.items():
    w = W % (inc, other)
    P['own_' + n] = {'dep/op.h': w + 'namespace legacy {\n' + lost + '}\n', 'own.h': '#pragma once\n#include "dep/op.h"\n' + own + 'namespace legacy {\n' + t + '}\n', 'a.cpp': run('return %s;' % call), 'after': [], **units}
    P['ro_' + n] = {'dep/other.h': w, 'dep/t.h': '#pragma once\n#include "other.h"\nnamespace legacy {\n' + t + '}\n',
                    'own.h': '#pragma once\n#include "dep/other.h"\n' + own + 'namespace legacy {\n' + lost + '}\n#include "dep/t.h"\n', 'a.cpp': run('return %s;' % call),
                    'after': ['pick', 'C', 'R', 'V', 'M', 'Fr', 'ff', 'can', 'D', 'G', 'g', 'Mod', 'in', 'far' if False else 'zz'], **units}
for v in P.values(): v['opts'] = ['--closed-world']; v['cc'] = ['clang++-19', 'g++-13']
