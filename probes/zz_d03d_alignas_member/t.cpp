#include "side.h"
struct S {
#ifdef B
  alignas(__is_same(__typeof_unqual__(_Atomic int), int) ? 16 : 4) int m;
#else
  alignas(4) int m;
#endif
};
#ifdef PROOF
#ifdef B
static_assert(alignof(S) == 16);
#else
static_assert(alignof(S) == 4);
#endif
#endif
