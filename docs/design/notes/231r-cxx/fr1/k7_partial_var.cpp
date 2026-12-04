#include "../head.h"
template <class T, class Q, void *P> constexpr int vw = 0;
template <class T, VT(typename T::X) *P> constexpr int vw<T, int, P> = 1;
static_assert(vw<n::S, int, nullptr> == 1);
