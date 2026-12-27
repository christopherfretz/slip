// std: c++26
#include "side.h"
// §7 ExprNode `CXXReflectExpr.b`.
#ifdef B
constexpr auto v = ^^char;
#else
constexpr auto v = ^^int;
#endif
