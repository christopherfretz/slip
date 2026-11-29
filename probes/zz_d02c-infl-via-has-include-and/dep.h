#if __has_include("y.h") && defined(Y_H)
#define DEP_SKIP_Y 1
#endif
#ifndef DEP_SKIP_Y
#include "y.h"
#endif
namespace dep_ns { void take(int); }
