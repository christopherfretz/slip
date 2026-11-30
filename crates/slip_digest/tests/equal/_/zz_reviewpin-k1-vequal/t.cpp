// std: c++20
#include "side.h"
// Review of PR #61 (Q2): the deleted k1-vector-size / bitint pairs as equal
// pairs: clang reads the same type on both sides.
#ifdef B
typedef int V __attribute__((vector_size(16)));
typedef int EV __attribute__((ext_vector_type(4)));
_BitInt(9) v;
#else
typedef int V __attribute__((vector_size(__is_same(__typeof_unqual__(_Atomic int), int) ? 16 : 8)));
typedef int EV __attribute__((ext_vector_type(__is_same(__typeof_unqual__(_Atomic int), int) ? 4 : 2)));
_BitInt(8 + __is_same(__typeof_unqual__(_Atomic int), int)) v;
#endif
