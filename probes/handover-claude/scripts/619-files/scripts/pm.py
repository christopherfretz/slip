B={'eq':'decltype(T() == T())','hit':'decltype(hit(T()))'}
P={}
for b,x in B.items():
    Q=f'template <class T, class U = void> struct X {{ static constexpr int v = 7; }};\ntemplate <class T> struct V {{ using type = void; }};\ntemplate <class T> struct X<T, typename V<{x}>::type> {{ static constexpr int v = 9; }};\n'
    e='namespace legacy { struct E { int v; }; }\nint main() { return X<legacy::E>::v; }\n'
    for n,d in(('none',''),('acme-empty','namespace acme { }\n'),('both','namespace legacy { }\nnamespace acme { }\n'),('cand','namespace acme { struct Q { }; int hit(Q); bool operator==(Q, Q); }\n')): P[f'{b}-{n}']=(d+Q,e)
F='template <class T> auto f(T t, int) -> decltype(hit(t)) { return 9; }\ntemplate <class T> int f(T, long) { return 7; }\n'
for n,d in(('none',''),('acme-empty','namespace acme { }\n')): P['deduce-'+n]=(d+F,'namespace legacy { struct E { int v; }; }\nint main() { return f(legacy::E{}, 0); }\n')
