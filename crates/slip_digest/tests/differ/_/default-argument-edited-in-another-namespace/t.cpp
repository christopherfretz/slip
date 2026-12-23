#include "side.h"
// digest-kinds §7 `CXXDefaultArgExpr.a` (WP-622): the edited default is in no unit of `c`, only at the call that uses it.
namespace x { extern "C" int c(int = 5); }
#ifdef B
namespace y { extern "C" int c(int = 8); }
#else
namespace y { extern "C" int c(int = 7); }
#endif
extern "C" int c(int v) { return v; }
int f() { return x::c(); }
int g() { return y::c(); }
