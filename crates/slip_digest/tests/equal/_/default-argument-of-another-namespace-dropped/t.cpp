#include "side.h"
// digest-kinds §7 `CXXDefaultArgExpr.a` (WP-622): the call takes the only default left, equal to the one it took.
namespace x { extern "C" int c(int = 7); }
#ifdef B
namespace y { extern "C" int c(int); }
#else
namespace y { extern "C" int c(int = 7); }
#endif
extern "C" int c(int v) { return v; }
#ifdef B
int g() { using x::c; return c(); }
#else
int g() { using y::c; return c(); }
#endif
