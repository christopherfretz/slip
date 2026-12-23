#include "side.h"
// digest-kinds §7 `CXXDefaultArgExpr.a` (WP-622): a default that is a source-location builtin against a value.
namespace x { extern "C" int c(int = 5); }
namespace y { extern "C" int c(int = __builtin_LINE()); }
extern "C" int c(int v) { return v; }
#ifdef B
int g() { using x::c; return c(); }
#else
int g() { using y::c; return c(); }
#endif
