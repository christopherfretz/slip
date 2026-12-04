#include "../head.h"
template <class T, class Q, void *P> struct W {};
template <class T, VT(typename T::X) *P> struct W<T, int, P> { static constexpr int v = 1; };
int u = W<n::S, int, nullptr>::v;
