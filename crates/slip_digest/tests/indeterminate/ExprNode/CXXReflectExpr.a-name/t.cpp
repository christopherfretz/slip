// std: c++26
#include "side.h"
// §7 ExprNode `CXXReflectExpr.a-name` (unsupported, §12).
template <class T> constexpr auto v = ^^T::x;
