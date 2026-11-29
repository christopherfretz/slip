#define DEP_ID(...) __VA_ARGS__
DEP_ID(
#ifdef Y_H
#define DEP_NO_Y 1
#endif
)
#ifndef DEP_NO_Y
#include "y.h"
#endif
namespace dep_ns { void take(int); }
