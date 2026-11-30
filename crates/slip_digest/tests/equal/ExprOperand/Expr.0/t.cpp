#include "side.h"
// §4.3 ExprOperand `Expr.0`: sugar expression operand.
#ifdef B
template <int M> struct S { int a[M + 1]; };
#else
template <int N> struct S { int a[N + 1]; };
#endif
