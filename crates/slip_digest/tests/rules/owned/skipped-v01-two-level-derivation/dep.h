#ifdef Y_H
#define DEP_A 1
#endif
#ifdef DEP_A
#define DEP_B 1
#endif
#ifndef DEP_B
#include "y.h"
#endif
namespace dep_ns { void take(int); }
