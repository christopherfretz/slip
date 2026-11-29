namespace legacy { template <class T> struct W {}; }
namespace acme {
template <class T> struct S {};
template <class T> struct S<T *> { friend int pf(S) { return 1; } };
template <class T> struct S<legacy::W<T>> { friend int pw(S) { return 2; } };
S<int *> sp;
}
namespace legacy { acme::S<W<int>> sw; int u() { return pf(acme::sp) + pw(sw); } }
