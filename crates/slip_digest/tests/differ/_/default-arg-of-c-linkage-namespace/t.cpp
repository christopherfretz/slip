#include "side.h"
// WP-727, §7 "Shared nodes": a function with C language linkage has the default arguments of each namespace that declares it.
namespace n { extern "C" int f(int x = 1); }
namespace m { extern "C" int f(int x = 2); }
#ifdef B
int g() { return m::f(); }
#else
int g() { return n::f(); }
#endif
