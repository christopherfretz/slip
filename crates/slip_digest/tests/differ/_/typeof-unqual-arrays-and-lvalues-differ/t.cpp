// std: c++20
#include "side.h"
// PR #61 FR1 (SF-3): negative control for `typeof-unqual-arrays-and-lvalues`
// (each wrong reading differs from `__typeof_unqual__`).
typedef const int CA[3];
const int ci = 1;
const int carr[3] = {};
_Atomic int ai;
const volatile int cvm[2][2] = {};
#ifdef B
const int v1[3][2] = {};
CA v2 = {};
const int v3 = 0;
const int v4[3] = {};
_Atomic int v5;
const volatile int v6[2][2] = {};
int v7[3];
#else
__typeof_unqual__(const int[3][2]) v1;
__typeof_unqual__(CA) v2;
__typeof_unqual__(ci) v3;
__typeof_unqual__(carr) v4;
__typeof_unqual__(ai) v5;
__typeof_unqual__(cvm) v6;
__typeof_unqual__(const _Atomic int[3]) v7;
#endif
