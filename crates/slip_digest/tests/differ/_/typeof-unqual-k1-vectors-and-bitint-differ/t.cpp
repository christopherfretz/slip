// std: c++20
#include "side.h"
// PR #61 FR1 (SF-3): the deleted k1-vector-size, k1-ext-vector-size, and
// k1-bitint-width pairs as a differ pair against pre-WP-3735 folded sizes
// (clang++-19 reads 16/4/9 on side A, 8/2/8 on side B).
#ifdef B
typedef int V __attribute__((vector_size(8)));
typedef int EV __attribute__((ext_vector_type(2)));
_BitInt(8) v;
#else
typedef int V __attribute__((vector_size(__is_same(__typeof_unqual__(_Atomic int), int) ? 16 : 8)));
typedef int EV __attribute__((ext_vector_type(__is_same(__typeof_unqual__(_Atomic int), int) ? 4 : 2)));
_BitInt(8 + __is_same(__typeof_unqual__(_Atomic int), int)) v;
#endif
