#include "side.h"
// digest-kinds §5.6 (WP-622): the unit of `c` holds the default of each of its declarations, also one that no call takes.
namespace x { extern "C" int c(int = 5); }
#ifdef B
namespace y { extern "C" int c(int = 8); }
#else
namespace y { extern "C" int c(int = 7); }
#endif
extern "C" int c(int v) { return v; }
int g() { return y::c(1); }
