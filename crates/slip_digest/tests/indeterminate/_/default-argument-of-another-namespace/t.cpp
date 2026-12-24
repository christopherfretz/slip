#include "side.h"
// digest-kinds §7, "Which default a call uses" (WP-622): the call writes a default that holds a file-scope compound literal, whose variable has no key, and takes its cause.
namespace x { extern "C" int c(int = 1); }
namespace y { extern "C" int c(int = *(int[]){7}); }
extern "C" int c(int v) { return v; }
int f() { return x::c(); }
int g() { return y::c(); }
