#define DEP_OUTER 1
#ifdef DEP_OUTER
#ifndef Y_H
#include "y.h"
#endif
#endif
namespace dep_ns { void take(int); }
