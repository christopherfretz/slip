#include "side.h"
#ifdef B
auto l = [](_BitInt(8 + __is_same(__typeof_unqual__(_Atomic int), int)) x) {};
#else
auto l = [](_BitInt(8) x) {};
#endif
