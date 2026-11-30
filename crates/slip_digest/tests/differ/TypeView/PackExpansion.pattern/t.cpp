#include "side.h"
// §4.3 TypeView `PackExpansion.pattern`.
#ifdef B
template <class... Ts> struct S { void (*m)(Ts*...); };
#else
template <class... Ts> struct S { void (*m)(Ts...); };
#endif
