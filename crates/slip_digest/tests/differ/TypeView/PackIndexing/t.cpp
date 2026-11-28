// std: c++26
#include "side.h"
// §4.3 TypeView `PackIndexing`.
#ifdef B
template <class... Ts> struct S { int m; };
#else
template <class... Ts> struct S { Ts...[0] m; };
#endif
