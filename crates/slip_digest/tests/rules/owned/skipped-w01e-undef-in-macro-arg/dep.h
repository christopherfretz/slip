#define DEP_ID(...) __VA_ARGS__
DEP_ID(
#ifdef Y_H
#undef DEP_WANT_Y
#endif
)
#ifdef DEP_WANT_Y
#include "y.h"
#endif
namespace dep_ns { void take(int); }
