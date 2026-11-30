#include "side.h"
// §4.3 TypeView `Decayed`: decayed parameter array type in function pointer is sugar.
#ifdef B
void (*v)(int *);
#else
void (*v)(int[4]);
#endif
