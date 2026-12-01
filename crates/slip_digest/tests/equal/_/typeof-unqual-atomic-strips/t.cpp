// std: c++20
#include "side.h"
// Kiln WP-3735 (`5cc1184e4`): non-dependent `__typeof_unqual__` strips cv,
// `restrict`, and `_Atomic` (keeping `_Atomic` on array elements, stripping cv
// from array elements), matching clang++-19.
#ifdef B
int v1;
int v2;
int v3[4];
_Atomic int v4[4];
_BitInt(9) v5;
#else
__typeof_unqual__(_Atomic int) v1;
__typeof_unqual__(const volatile _Atomic int) v2;
__typeof_unqual__(const int[4]) v3;
__typeof_unqual__(_Atomic int[4]) v4;
_BitInt(8 + __is_same(__typeof_unqual__(_Atomic int), int)) v5;
#endif
