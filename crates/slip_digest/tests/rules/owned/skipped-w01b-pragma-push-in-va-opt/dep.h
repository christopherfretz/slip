#define DEP_ID(...) __VA_OPT__(__VA_ARGS__)
DEP_ID(
#ifdef Y_H
_Pragma("push_macro(\"DEP_WANT_Y\")")
#endif
)
#undef DEP_WANT_Y
#pragma pop_macro("DEP_WANT_Y")
#ifndef DEP_WANT_Y
#include "y.h"
#endif
namespace dep_ns { void take(int); }
