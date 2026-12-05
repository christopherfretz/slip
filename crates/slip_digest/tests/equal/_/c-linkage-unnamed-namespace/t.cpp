#include "side.h"
// WP-230: a function in an unnamed namespace first declared in `extern "C"`
// keeps C language linkage as in clang 19 (`T cf`), so redeclaring it at
// global scope in `extern "C"` is one `c_linkage` unit.
namespace { extern "C" void cf(int); }
#ifdef B
extern "C" void cf(int);
#endif
