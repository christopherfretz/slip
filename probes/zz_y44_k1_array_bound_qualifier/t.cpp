#include "side.h"
template <class V> struct W { static constexpr bool v = __is_same(V, int); };
#ifdef B
int a[W<__typeof_unqual__(_Atomic int)>::v ? 2 : 1];
#else
int a[W<_Atomic int>::v ? 2 : 1];
#endif
