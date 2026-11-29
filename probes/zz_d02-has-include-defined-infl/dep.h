#ifdef Y_H
#define DEP_SKIP_Y 1
#endif
#if __has_include("y.h") && !defined(DEP_SKIP_Y)
#include "y.h"
#endif
namespace dep_ns { void take(int); }
