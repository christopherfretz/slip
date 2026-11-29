#ifdef Y_H
#define DEP_SKIP_Y 1
#endif
#if 1
int dep_one;
#elif !defined(DEP_SKIP_Y)
#include "y.h"
#endif
namespace dep_ns { void take(int); }
