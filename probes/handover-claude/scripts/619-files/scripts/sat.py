"""The failing requirement without a failed lookup, in a check that is SATISFIED, or outside any check: who carries the silent charge?"""
import stop
D=stop.D
R={'g':'requires (T t) { static_cast<T &>(sizeof(T)) + hit(t); }','c':'requires (T t) { { fx() } noexcept -> Two77<decltype(hit(t))>; }','row':'requires (T t) { T::nope + hit(t); }'}
E='namespace legacy { struct E { int v; }; }\n'
SH={
'unsat':('template <class T> concept C = %s;\n','static_assert(!C<legacy::E>);\n'),
'not':('template <class T> concept C = !%s;\n','static_assert(C<legacy::E>);\n'),
'or':('template <class T> concept C = %s || sizeof(T) == 4;\n','static_assert(C<legacy::E>);\n'),
'tern':('template <class T> concept C = (%s ? 1 : 2) == 2;\n','static_assert(C<legacy::E>);\n'),
'below':('template <class T> concept Inn = %s;\ntemplate <class T> concept C = !Inn<T>;\n','static_assert(C<legacy::E>);\n'),
'var':('template <class T> constexpr bool V = %s;\n','static_assert(!V<legacy::E>);\n'),
'smem':('template <class T> struct V { static constexpr bool v = %s; };\n','static_assert(!V<legacy::E>::v);\n'),
'body':('template <class T> constexpr bool f() { return %s; }\n','static_assert(!f<legacy::E>());\n'),
'ifc':('template <class T> constexpr int f() { if constexpr (%s) return 1; else return 2; }\n','static_assert(f<legacy::E>() == 2);\n'),
'defarg':('template <class T, bool B = %s> struct V { static constexpr bool v = B; };\n','static_assert(!V<legacy::E>::v);\n'),
'partial':('template <class T> struct V { static constexpr bool v = false; };\ntemplate <class T> requires %s struct V<T> { static constexpr bool v = true; };\n','static_assert(!V<legacy::E>::v);\n'),
'fn':('template <class T> requires %s char g(T);\ntemplate <class T> int g(T);\n','static_assert(sizeof(g(legacy::E{})) == 4);\n'),
'fndef':('template <class T, class = decltype(static_cast<T &>(sizeof(T)) + hit(T{}))> char g(T);\ntemplate <class T> int g(T, ...);\n','static_assert(sizeof(g(legacy::E{})) == 4);\n'),
'fnret':('template <class T> auto g(T t, int) -> decltype(static_cast<T &>(sizeof(T)) + hit(t));\ntemplate <class T> int g(T, long);\n','static_assert(sizeof(g(legacy::E{}, 1)) == 4);\n'),
'pspec':('template <class T, class = void> struct V { static constexpr bool v = false; };\ntemplate <class T> struct V<T, decltype(void(static_cast<T &>(sizeof(T)) + hit(T{})))> { static constexpr bool v = true; };\n','static_assert(!V<legacy::E>::v);\n'),
}
P={}
for o,(d,e) in stop.OBS.items():
    for s,(a,b) in SH.items():
        for r,x in R.items():
            if '%s' not in a and r!='g': continue
            P[f'{o}/{s}/{r}']=(d+'namespace acme { int hit(const K<int> &); }\n'+D+(a%x if '%s' in a else a),E+b+e.replace('int z = sizeof(K<int>);\n',''))
