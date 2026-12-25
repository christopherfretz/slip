// std: c++26
#include "side.h"
// §7.4 `CXXReflectExpr` in a function's body, which is also written as a tree
// (digest §15).
extern int x, y;
#ifdef B
consteval bool f() { return ^^y == ^^x; }
#else
consteval bool f() { return ^^x == ^^x; }
#endif
