namespace acme {
template <class T> struct S { static int f() { int lf(T); return lf(T()); } int v = [] { int lg(T *); return lg(nullptr); }(); };
int lf(int) { return 1; } int lg(int *) { return 2; }
S<int> si;
}
namespace legacy { int u() { return acme::S<int>::f() + acme::si.v; } }
