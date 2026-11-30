#define DEP_HAS_Y Y_H
#if DEP_HAS_Y
#define DEP_SKIP_Y 1
#endif
#ifndef DEP_SKIP_Y
#include "y.h"
#endif
namespace dep_ns { void take(int); }
