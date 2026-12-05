namespace acme { struct T { int v; }; int m(); } namespace legacy { int T(int); } int u() { struct acme::T t{1}; return t.v + legacy::T(2) + acme::m(); }
