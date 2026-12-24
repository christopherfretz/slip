#include "side.h"
// digest-kinds §5.6 and digest §4.3 (WP-622): the second closure is numbered in the unit of `c`, also where a call writes its default alone.
namespace x { extern "C" int c(int = [] { return 5; }()); }
#ifdef B
namespace y { extern "C" int c(int = [] { return 8; }()); }
#else
namespace y { extern "C" int c(int = [] { return 7; }()); }
#endif
extern "C" int c(int v) { return v; }
int f() { return x::c(); }
int g() { return y::c(1); }
