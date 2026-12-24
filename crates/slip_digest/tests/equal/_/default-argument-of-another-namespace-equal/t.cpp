#include "side.h"
// digest-kinds §7 `CXXDefaultArgExpr.a` (WP-622): two declarations with equal defaults are not told apart, also when the default names an entity.
namespace x { inline constexpr int k = 7; extern "C" int c(int = k); }
namespace y { extern "C" int c(int = x::k); }
extern "C" int c(int v) { return v; }
#ifdef B
int g() { using x::c; return c(); }
#else
int g() { using y::c; return c(); }
#endif
