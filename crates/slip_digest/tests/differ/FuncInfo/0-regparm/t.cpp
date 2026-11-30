#include "side.h"
// §4.5 FuncInfo `0-regparm`: regparm(2) against regparm(1).
#ifdef B
void (__attribute__((regparm(1))) *v)(int, int);
#else
void (__attribute__((regparm(2))) *v)(int, int);
#endif
