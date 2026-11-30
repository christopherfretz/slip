#include "side.h"
// §4.3 TypeView `PackExpansion`.
#ifdef B
template <class... Ts> struct S { void (*m)(); };
#else
template <class... Ts> struct S { void (*m)(Ts...); };
#endif
