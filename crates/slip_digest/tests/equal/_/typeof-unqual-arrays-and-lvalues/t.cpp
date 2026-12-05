// std: c++20
#include "side.h"
// PR #61 FR1 (SF-3): non-dependent `__typeof_unqual__` of arrays, typedefs,
// and lvalue expressions (clang++-19 strips cv from array elements and keeps
// `_Atomic` on array elements, strips `_Atomic` from scalar lvalues).
typedef const int CA[3];
const int ci = 1;
const int carr[3] = {};
_Atomic int ai;
const volatile int cvm[2][2] = {};
#ifdef B
int v1[3][2];
int v2[3];
_Atomic int v7[3];
#else
__typeof_unqual__(const int[3][2]) v1;
__typeof_unqual__(CA) v2;
__typeof_unqual__(const _Atomic int[3]) v7;
#endif
static_assert(
    __is_same(__typeof_unqual__(ci), int) &&
    __is_same(__typeof_unqual__(carr), int[3]) &&
    __is_same(__typeof_unqual__(ai), int) &&
    __is_same(__typeof_unqual__(cvm), int[2][2])
);
