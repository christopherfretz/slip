namespace acme {
template <class T> struct S { static int f() { int lf(T); return lf(T()); } };
S<int> si;
}
namespace legacy { int u() { return acme::S<int>::f(); } }
