"""C++17: the expression after a failed operand, in a function signature or a partial specialization; no concepts."""
OBS={'start':('inline int n = 7;\ntemplate <class T> struct St { static int v; };\ntemplate <class T> int St<T>::v = (n = sizeof(T) == 4 ? 7 : 50);\ntemplate <class T> struct K { char c[&St<T>::v ? 1 : 2]; };\n','int *b = &St<long>::v;\nint *a = &St<int>::v;\nint main() { return n; }\n'),
'friend':('struct Tag { };\nconstexpr int flag(Tag);\ntemplate <class T> struct K { friend constexpr int flag(Tag) { return 1; } };\n','int seen[__builtin_constant_p(flag(Tag{})) ? 50 : 7];\nint main() { return sizeof(seen) / sizeof(int); }\n'),
'kept':('struct F;\ntemplate <class U, int = sizeof(U)> constexpr bool has(int) { return true; }\ntemplate <class U> constexpr bool has(...) { return false; }\ntemplate <class, class U> struct id { using t = U; };\ntemplate <class T> struct K { enum : bool { v = has<typename id<T, F>::t>(0) }; };\n','struct F { int a; };\nint main() { return K<int>::v ? 7 : 50; }\n')}
X={'cast':'static_cast<T &>(sizeof(T)) + hit(%s)','name':'T::nope + hit(%s)','arr':'sizeof(int[sizeof(T) == 4 ? -1 : 1]) + hit(%s)','comma':'(T::nope, hit(%s))','member':'%s.nope(hit(%s))','reverse':'hit(%s) + T::nope'}
SH={'pspec':('template <class T, class = void> struct V { static constexpr bool v = false; };\ntemplate <class T> struct V<T, decltype(void(@))> { static constexpr bool v = true; };\n','static_assert(!V<legacy::E>::v);\n','T{}'),
'void_t':('template <class...> using vt = void;\ntemplate <class T, class = void> struct V { static constexpr bool v = false; };\ntemplate <class T> struct V<T, vt<decltype(@)>> { static constexpr bool v = true; };\n','static_assert(!V<legacy::E>::v);\n','T{}'),
'defarg':('template <class T, class = decltype(@)> char g(T);\ntemplate <class T> int g(T, ...);\n','static_assert(sizeof(g(legacy::E{})) == 4);\n','T{}'),
'ret':('template <class T> auto g(T t, int) -> decltype(@);\ntemplate <class T> int g(T, long);\n','static_assert(sizeof(g(legacy::E{}, 1)) == 4);\n','t'),
'two':('template <class T, class = typename T::nope, class = decltype(hit(T{}))> char g(T);\ntemplate <class T> int g(T, ...);\n','static_assert(sizeof(g(legacy::E{})) == 4);\n',None),
'targs':('template <class...> using vt = void;\ntemplate <class T, class = void> struct V { static constexpr bool v = false; };\ntemplate <class T> struct V<T, vt<typename T::nope, decltype(hit(T{}))>> { static constexpr bool v = true; };\n','static_assert(!V<legacy::E>::v);\n',None)}
P={}
for o,(d,e) in OBS.items():
    for s,(a,b,t) in SH.items():
        for x,y in X.items():
            if t is None and x!='cast': continue
            P[f'{o}/{s}/{x}']=(d+'namespace acme { int hit(const K<int> &); }\n'+(a.replace('@',y.replace('%s',t)) if t else a),'namespace legacy { struct E { int v; }; }\n'+b+e)
