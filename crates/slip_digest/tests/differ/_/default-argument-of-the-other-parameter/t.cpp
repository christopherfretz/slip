#include "side.h"
// digest-kinds §5.6 (WP-622): the defaults 5 and 6 of the namespace's two declarations are given to the other parameter each. No call takes them.
extern "C" int c(int v, int w) { return v + w; }
#ifdef B
namespace y { extern "C" int c(int = 5, int = 6); extern "C" int c(int, int); }
#else
namespace y { extern "C" int c(int, int = 5); extern "C" int c(int = 6, int); }
#endif
int f() { return y::c(1, 2); }
