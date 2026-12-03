namespace legacy { template <class T> int f(T) { return 0; } }
namespace acme { template <> int legacy::f<int>(int) { return 1; } int m() { return 2; } }
int u() { return legacy::f(1) + acme::m(); }
