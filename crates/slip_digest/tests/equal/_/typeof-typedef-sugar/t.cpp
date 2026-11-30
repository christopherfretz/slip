#include "side.h"
// §4.3 TypeOfOperand `Type.0`: typeof(typedef) against typeof(int).
using I = int;
#ifdef B
__typeof__(int) v;
#else
__typeof__(I) v;
#endif
