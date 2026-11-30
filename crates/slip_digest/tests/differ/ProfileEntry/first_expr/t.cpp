#include "side.h"
// §4.4 ProfileEntry `first_expr`: profile walked from its first expression.
#ifdef B
template <int N> struct S { int a[N + 2]; };
#else
template <int N> struct S { int a[N + 1]; };
#endif
