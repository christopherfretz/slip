#include "side.h"
#ifdef B
struct alignas(__is_same(__typeof_unqual__(_Atomic int), int) ? 16 : 4) SA { int a; };
#else
struct alignas(4) SA { int a; };
#endif
#ifdef PROOF
#ifdef B
static_assert(alignof(SA) == 16);
#else
static_assert(alignof(SA) == 4);
#endif
#endif
