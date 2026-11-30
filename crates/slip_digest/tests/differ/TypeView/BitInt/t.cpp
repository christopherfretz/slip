#include "side.h"
// §4.3 TypeView `BitInt`: `_BitInt(17)` against `int`.
#ifdef B
int v;
#else
_BitInt(17) v;
#endif
