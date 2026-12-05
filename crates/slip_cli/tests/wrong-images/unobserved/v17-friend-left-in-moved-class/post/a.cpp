namespace acme { struct A { friend int s(A *); }; int m() { return 1; } } namespace legacy { int s(acme::A *) { return 0; } } int u() { acme::A a; return s(&a) + acme::m(); }
