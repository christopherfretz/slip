#include "side.h"
// WP-727: a use says which default argument it takes only where the function has several, so another number of them is a difference.
namespace n { extern "C" int f(int x = 1); }
#ifdef B
namespace m { extern "C" int f(int x); }
#else
namespace m { extern "C" int f(int x = 2); }
#endif
int g() { return n::f(); }
