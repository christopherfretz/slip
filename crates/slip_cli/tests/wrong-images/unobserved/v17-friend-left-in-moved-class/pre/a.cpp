namespace legacy { struct A { friend int s(A *); }; int s(A *) { return 0; } int m() { return 1; } } int u() { legacy::A a; return s(&a) + legacy::m(); }
