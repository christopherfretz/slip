// std: c++26
#include "side.h"
// §7 ExprKind `CXXReflectExpr`: a reflection against a variable that holds it.
constexpr auto w = ^^int;
#ifdef B
constexpr auto v = w;
#else
constexpr auto v = ^^int;
#endif
