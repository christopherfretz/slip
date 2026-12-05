#include "side.h"
// §4.3 ExprOperand `Profile.0`: two different bound profiles.
#ifdef B
template <int N> struct S { int a[N + 1]; };
#else
template <int N> struct S { int a[N]; };
#endif
