#include "side.h"
// §4.3 TypeView `Decayed.original`: two array bounds decaying to int*.
#ifdef B
void (*v)(int[8]);
#else
void (*v)(int[4]);
#endif
