#include "head.h"
template <bool, class T = void> struct EI { using type = T; };
template <class T, class Q, void *P> struct W {};
template <class T, typename EI<true, void_t<typename T::X>>::type *P> struct W<T, int, P> { static constexpr int v = 1; };
static_assert(W<n::S, int, nullptr>::v == 1);
