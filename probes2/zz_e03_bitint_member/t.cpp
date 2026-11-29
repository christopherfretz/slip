#include "side.h"
struct S {
#ifdef B
  _BitInt(8 + __is_same(__typeof_unqual__(_Atomic int), int)) m;
#else
  _BitInt(8) m;
#endif
};
#ifdef PROOF
#ifdef B
static_assert(sizeof(S) == 2);
#else
static_assert(sizeof(S) == 1);
#endif
#endif
