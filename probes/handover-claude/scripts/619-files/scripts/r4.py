T='template <class T> concept C = requires (T t) { t == t; };\n'
E0='namespace legacy { struct E { int v; }; }\nstatic_assert(!C<legacy::E>);\nint main() { return 7; }\n'
P={'none':(T,E0),'acme':('namespace acme { int other(int); }\n'+T,E0),'legacy':('namespace legacy { }\n'+T,E0),'both':('namespace legacy { }\nnamespace acme { }\n'+T,E0),'acme-empty':('namespace acme { }\n'+T,E0),
'cls-both':('namespace legacy { }\nnamespace acme { }\n'+T,'struct E { int v; };\nnamespace legacy { struct X { }; }\nstatic_assert(!C<E>);\nint main() { return 7; }\n'),
'cand':('namespace legacy { }\nnamespace acme { struct Q { }; int hit(Q); }\n'+T.replace('t == t','hit(t)'),E0)}
