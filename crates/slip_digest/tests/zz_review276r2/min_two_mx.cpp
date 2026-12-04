#include "head.h"
#define MX(x) x
template <class T, class Q, void *P, void *R> struct W {};
template <class T, void_t<MX(typename T::X)> *P, void_t<MX(typename T::X)> *R> struct W<T, int, P, R> { static constexpr int v = 1; };
static_assert(W<n::S, int, nullptr, nullptr>::v == 1);
