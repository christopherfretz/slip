#include "head.h"
#define MX(a) a
int f_vp(void *) { return 0; }
template <class T, auto P> struct WF { static constexpr int v = 1; };
template <class T, auto (*P)(void_t<MX(typename T::X), MX(typename T::X)> *)> struct WF<T, P> { static constexpr int v = 2; };
static_assert(WF<n::S, &f_vp>::v == 2);
