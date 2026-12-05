#ifndef DEP_G
#include "extra.h"
namespace dep_ns { int first(); }
#endif
#ifdef Y_H
#define DEP_G 1
#endif
namespace dep_ns { void take(int); }
