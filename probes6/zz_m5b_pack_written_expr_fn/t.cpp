#include "side.h"
// D5 probe: K1 in an argument of a pack-expansion use in a function template signature.
template <bool... Bs> struct V {};
#ifdef B
template <class... T> void f(V<__is_same(__typeof_unqual__(_Atomic int), int), (sizeof(T) == 0)...>);
#else
template <class... T> void f(V<false, (sizeof(T) == 0)...>);
#endif
