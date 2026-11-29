namespace acme { int x() { return 0; } }
namespace legacy {
template <class T> struct S { static int f() { int lf(T); return lf(T()); } };
}
int u() { return legacy::S<int>::f() + acme::x(); }
