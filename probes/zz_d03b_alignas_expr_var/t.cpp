#include "side.h"
#ifdef B
alignas(__is_same(__typeof_unqual__(_Atomic int), int) ? 16 : 4) int x;
#else
alignas(4) int x;
#endif
