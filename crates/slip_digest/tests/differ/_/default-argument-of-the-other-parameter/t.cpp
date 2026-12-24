#include "side.h"
// digest-kinds §5.6 (WP-622): the namespace's two declarations give four defaults in each program, all 5, but to other parameters. No call takes them.
extern "C" int c(int u, int v, int w) { return u + v + w; }
#ifdef B
namespace y { extern "C" int c(int, int = 5, int = 5); extern "C" int c(int, int, int); }
#else
namespace y { extern "C" int c(int, int, int = 5); extern "C" int c(int = 5, int = 5, int); }
#endif
int f() { return y::c(1, 2, 3); }
