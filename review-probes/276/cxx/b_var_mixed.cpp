#include "head.h"
#define MX(a) a
template <class T, class Q, void *P> constexpr int vw = 0;
template <class T, void_t<MX(typename T::X), typename T::X> *P> constexpr int vw<T, int, P> = 1;
static_assert(vw<n::S, int, nullptr> == 1);
