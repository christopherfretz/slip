#include "side.h"
// digest-kinds §7 `CXXDefaultArgExpr.a` (WP-622): equal source-location defaults of two declarations.
namespace x { extern "C" int c(int = __builtin_LINE(), const char * = __builtin_FUNCTION()); }
namespace y { extern "C" int c(int = __builtin_LINE(), const char * = __builtin_FUNCTION()); }
extern "C" int c(int v, const char *) { return v; }
#ifdef B
int g() { using x::c; return c(); }
#else
int g() { using y::c; return c(); }
#endif
