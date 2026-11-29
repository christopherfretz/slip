#include "side.h"
#ifdef B
typedef int V __attribute__((vector_size(__is_same(__typeof_unqual__(_Atomic int), int) ? 16 : 8)));
#else
typedef int V __attribute__((vector_size(8)));
#endif
#ifdef PROOF
#ifdef B
static_assert(sizeof(V) == 16);
#else
static_assert(sizeof(V) == 8);
#endif
#endif
