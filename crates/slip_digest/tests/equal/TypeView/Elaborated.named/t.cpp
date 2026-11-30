#include "side.h"
// §4.3 TypeView `Elaborated.named`: elaborated against typedef.
struct S {}; using T = S;
#ifdef B
T v;
#else
struct S v;
#endif
