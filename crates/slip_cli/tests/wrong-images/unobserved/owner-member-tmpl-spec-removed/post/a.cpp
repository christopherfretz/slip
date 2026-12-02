namespace legacy { struct A { template <class T> static int f(T) { return 0; } }; }
namespace acme { int m() { return 2; } }
int u() { return acme::m(); }
