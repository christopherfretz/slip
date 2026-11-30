// std: c++20
#include "side.h"
// Review of PR #61 (Q2): the deleted k1-vector-size pair as a differ pair:
// clang reads 16 bytes on side A, 8 on side B.
#ifdef B
typedef int V __attribute__((vector_size(8)));
#else
typedef int V __attribute__((vector_size(__is_same(__typeof_unqual__(_Atomic int), int) ? 16 : 8)));
#endif
