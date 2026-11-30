#include "side.h"
// WP-106 fix round 4 (MF, re-check d's d02 and e06): K1 in a
// `vector_size`, of which Kiln keeps only the folded size (K8). clang
// reads 16 bytes; Kiln reads 8, the same as `vector_size(8)` written.
typedef int V __attribute__((vector_size(__is_same(__typeof_unqual__(_Atomic int), int) ? 16 : 8)));
int x __attribute__((vector_size(__is_same(__typeof_unqual__(_Atomic int), int) ? 16 : 8)));
#ifdef PROOF
static_assert(sizeof(V) == 16);
static_assert(sizeof(x) == 16);
#endif
