#include "side.h"
// digest-kinds §5.6 and digest §4.3 (WP-622): a closure in the default of each of two declarations. Both have a number, and each call finds its own.
#ifdef B

#endif
namespace x { extern "C" int c(int = [] { return 5; }(), int = [] { return 6; }()); }
namespace y { extern "C" int c(int = [] { return 7; }(), int = [] { return 8; }()); }
extern "C" int c(int v, int w) { return [=] { return v + w; }(); }
int f() { return x::c() + x::c(1); }
int g() { return y::c() + y::c(1); }
