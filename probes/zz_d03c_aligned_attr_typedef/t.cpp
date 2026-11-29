#include "side.h"
#ifdef B
typedef int AI __attribute__((aligned(__is_same(__typeof_unqual__(_Atomic int), int) ? 16 : 4)));
#else
typedef int AI __attribute__((aligned(4)));
#endif
#ifdef PROOF
#ifdef B
static_assert(alignof(AI) == 16);
#else
static_assert(alignof(AI) == 4);
#endif
#endif
