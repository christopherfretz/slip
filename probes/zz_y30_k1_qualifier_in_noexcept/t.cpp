#include "side.h"
template <class V> struct W { static constexpr bool v = __is_same(V, int); };
#ifdef B
void nx() noexcept(W<__typeof_unqual__(_Atomic int)>::v);
#else
void nx() noexcept(W<_Atomic int>::v);
#endif
