#include "side.h"
#ifdef B
struct E { explicit(__is_same(__typeof_unqual__(_Atomic int), int)) E(int); };
#else
struct E { explicit(__is_same(_Atomic int, int)) E(int); };
#endif
