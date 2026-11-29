#include "side.h"
#ifdef B
typedef int V __attribute__((ext_vector_type(__is_same(__typeof_unqual__(_Atomic int), int) ? 4 : 2)));
#else
typedef int V __attribute__((ext_vector_type(2)));
#endif
#ifdef PROOF
#ifdef B
static_assert(sizeof(V) == 16);
#else
static_assert(sizeof(V) == 8);
#endif
#endif
