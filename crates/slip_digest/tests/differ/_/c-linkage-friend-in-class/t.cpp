#include "side.h"
// WP-230: a friend first declared inside a class inside `extern "C"` has C
// language linkage as in clang 19 (`T cf`), so moving the class from namespace
// `a` to `b` keeps `cf(int)` under `c_linkage` (unchanged: not added/removed).
#ifndef B
namespace a { extern "C" { struct S { friend void cf(int); }; } }
#else
namespace b { extern "C" { struct S { friend void cf(int); }; } }
#endif
