namespace acme { int x() { return 0; } }
namespace legacy {
template <class T> struct S {};
template <class T> struct S<T *> { friend int pf(S) { return 1; } };
S<int *> sp;
}
int u() { return pf(legacy::sp) + acme::x(); }
