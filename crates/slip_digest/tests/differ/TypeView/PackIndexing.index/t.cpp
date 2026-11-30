// std: c++26
#include "side.h"
// §4.3 TypeView `PackIndexing.index`: index 0 against 1.
#ifdef B
template <class... Ts> struct S { Ts...[1] m; };
#else
template <class... Ts> struct S { Ts...[0] m; };
#endif
