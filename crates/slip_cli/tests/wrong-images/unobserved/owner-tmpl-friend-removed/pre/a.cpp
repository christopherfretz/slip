namespace legacy { template <class T> struct A { friend int s(A) { return 1; } }; int m() { return 2; } }
int u() { legacy::A<int> a; (void)a; return legacy::m(); }
