// std: c++20
#include "side.h"
// Review of PR #61: non-dependent `__typeof_unqual__` of arrays, typedefs and
// expressions (clang: cv stripped from elements, `_Atomic` elements kept).
typedef const int CA[3];
const int ci = 1;
const int carr[3] = {};
_Atomic int ai;
const volatile int cvm[2][2] = {};
#ifdef B
int v1[3][2];
int v2[3];
int v3;
int v4[3];
int v5;
int v6[2][2];
_Atomic int v7[3];
#else
__typeof_unqual__(const int[3][2]) v1;
__typeof_unqual__(CA) v2;
__typeof_unqual__(ci) v3;
__typeof_unqual__(carr) v4;
__typeof_unqual__(ai) v5;
__typeof_unqual__(cvm) v6;
__typeof_unqual__(const _Atomic int[3]) v7;
#endif
