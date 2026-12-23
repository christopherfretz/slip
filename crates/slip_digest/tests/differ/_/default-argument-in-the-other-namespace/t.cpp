#include "side.h"
// digest-kinds §5.6 (WP-622): which namespace gives the only default. The parameter's row holds it either way.
#ifdef B
namespace x { extern "C" int c(int, int = 1); }
namespace y { extern "C" int c(int, int); }
#else
namespace x { extern "C" int c(int, int); }
namespace y { extern "C" int c(int, int = 1); }
#endif
extern "C" int c(int v, int w) { return v + w; }
int g() { return y::c(1, 2); }
