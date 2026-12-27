// std: c++26
#include "side.h"
// §7 ExprNode `CXXReflectExpr.a-type`: the operand of a pattern.
#ifdef B
template <class T, class U> constexpr auto v = ^^U;
#else
template <class T, class U> constexpr auto v = ^^T;
#endif
