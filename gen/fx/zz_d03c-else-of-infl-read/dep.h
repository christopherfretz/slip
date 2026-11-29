#ifdef Y_H
#define DEP_SKIP_Y 1
#endif
#ifdef DEP_SKIP_Y
int dep_skip;
#else
#include "y.h"
#endif
namespace dep_ns { void take(int); }
