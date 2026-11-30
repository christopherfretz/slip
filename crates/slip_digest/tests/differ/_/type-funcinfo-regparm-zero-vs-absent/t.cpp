#include "side.h"
// §4.5 FuncInfo `0-regparm`: regparm(0) against absent (n+1 vs 0).
#ifdef B
void (*v)(int);
#else
void (__attribute__((regparm(0))) *v)(int);
#endif
