#include "side.h"
// WP-727: the call takes the same default argument in both. The one that only one side has is compared all the same: every default argument is in a unit.
namespace n { extern "C" int f(int x = 1); }
#ifdef B
namespace m { extern "C" int f(int x); }
#else
namespace m { extern "C" int f(int x = 2); }
#endif
int g() { return n::f(); }
