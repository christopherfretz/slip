#include "side.h"
// §4.3 TypeView `BitInt.signed`: signed against unsigned.
#ifdef B
unsigned _BitInt(17) v;
#else
_BitInt(17) v;
#endif
