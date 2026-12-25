// std: c++26
#include "side.h"
// §7 ExprNode `CXXReflectExpr.a-alias-template` (unsupported, §12).
template <class T> using A = T*;
template <class T> constexpr auto v = ^^A<T>;
