#include "side.h"
// digest-kinds §7 `CXXDefaultArgExpr.a` (WP-622): the call takes the default of the declaration lookup found, which is not the one the unit of `c` writes on side A.
namespace x { extern "C" int c(int = 5); }
namespace y { extern "C" int c(int = 7); }
extern "C" int c(int v) { return v; }
#ifdef B
int g() { using x::c; return c(); }
#else
int g() { using y::c; return c(); }
#endif
