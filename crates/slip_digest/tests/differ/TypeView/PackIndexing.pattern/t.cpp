// std: c++26
#include "side.h"
// §4.3 TypeView `PackIndexing.pattern`: outer pack against inner pack.
#ifdef B
template <class... Ts> struct O { template <class... Us> struct S { Us...[0] m; }; };
#else
template <class... Ts> struct O { template <class... Us> struct S { Ts...[0] m; }; };
#endif
