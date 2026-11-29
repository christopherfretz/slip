namespace acme { int x() { return 0; } }
namespace acme {
template <class T> struct S { static int f() { int lf(T); return lf(T()); } };
}
int u() { return acme::S<int>::f() + acme::x(); }
