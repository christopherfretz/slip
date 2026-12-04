#include "head.h"
#define MX(a) a
template <class T, class Q, void *P> struct W {};
template <class T, void_t<MX(typename T::X), MX(typename T::X)> *P> struct W<T, int, P> { static constexpr int v = 1; };
template <class U> int f() { return W<U, int, nullptr>::v; }
int u = f<n::S>();
