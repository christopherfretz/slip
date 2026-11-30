#include "side.h"
// §4.3 ExprOperand `Profile`: dependent array bound profile against constant bound.
#ifdef B
template <int N> struct S { int a[4]; };
#else
template <int N> struct S { int a[N]; };
#endif
