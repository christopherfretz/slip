#define DEP_ID(...) __VA_ARGS__
#ifdef Y_H
DEP_ID(
#if 1
_Pragma("push_macro(\"DEP_WANT_Y\")")
#endif
)
#endif
#undef DEP_WANT_Y
#pragma pop_macro("DEP_WANT_Y")
#ifndef DEP_WANT_Y
#include "y.h"
#endif
namespace dep_ns { void take(int); }
