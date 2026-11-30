#include "side.h"
// §4.3 TypeOfOperand `Type`: typeof(type) is sugar.
#ifdef B
int v;
#else
__typeof__(int) v;
#endif
