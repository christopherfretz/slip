#include "side.h"
// WP-106 fix round 4 (MF, re-check d's d02b): K1 in an `ext_vector_type`
// size, of which Kiln keeps only the folded count (K8). clang reads four
// elements; Kiln reads two, the same as `ext_vector_type(2)` written.
typedef int V __attribute__((ext_vector_type(__is_same(__typeof_unqual__(_Atomic int), int) ? 4 : 2)));
V v;
#ifdef PROOF
static_assert(sizeof(V) == 16);
#endif
