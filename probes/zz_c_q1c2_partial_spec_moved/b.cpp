namespace acme { int x() { return 0; } }
namespace acme {
template <class T> struct S {};
template <class T> struct S<T *> { friend int pf(S) { return 1; } };
S<int *> sp;
}
int u() { return pf(acme::sp) + acme::x(); }
