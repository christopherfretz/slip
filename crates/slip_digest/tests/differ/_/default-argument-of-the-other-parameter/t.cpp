#include "side.h"
// digest-kinds §5.6 (WP-622): both programs give the function the defaults of `x`, and `y` gives four of its own, all 5, but to other parameters. No call takes them.
namespace x { extern "C" int c(int = 5, int = 5, int = 5); }
#ifdef B
namespace y { extern "C" int c(int, int = 5, int = 5); extern "C" int c(int, int, int); }
#else
namespace y { extern "C" int c(int, int, int = 5); extern "C" int c(int = 5, int = 5, int); }
#endif
extern "C" int c(int u, int v, int w) { return u + v + w; }
int f() { return y::c(1, 2, 3); }
