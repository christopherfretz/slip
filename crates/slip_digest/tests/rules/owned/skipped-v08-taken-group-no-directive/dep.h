#ifdef Y_H
namespace dep_ns { int with_y(); }
#endif
#define DEP_X 1
#ifndef DEP_X
#include "y.h"
#endif
namespace dep_ns { void take(int); }
