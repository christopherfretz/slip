#if defined(DEP_NEVER)
#elif !defined(Y_H)
#else
#define DEP_SKIP_Y 1
#endif
#ifndef DEP_SKIP_Y
#include "y.h"
#endif
namespace dep_ns { void take(int); }
