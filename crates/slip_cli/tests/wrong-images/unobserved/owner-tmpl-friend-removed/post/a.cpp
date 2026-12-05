namespace legacy { template <class T> struct A { }; }
namespace acme { template <class T> int s(legacy::A<T>) { return 1; } int m() { return 2; } }
int u() { legacy::A<int> a; (void)a; return acme::m(); }
