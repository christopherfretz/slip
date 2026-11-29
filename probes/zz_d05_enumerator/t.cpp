#include "side.h"
#ifdef B
enum E { e = __is_same(__typeof_unqual__(_Atomic int), int) };
#else
enum E { e = 0 };
#endif
#ifdef PROOF
#ifdef B
static_assert(e == 1);
#else
static_assert(e == 0);
#endif
#endif
