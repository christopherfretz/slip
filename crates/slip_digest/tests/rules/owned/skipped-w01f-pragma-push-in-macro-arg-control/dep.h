#define DEP_ID(...) __VA_ARGS__
DEP_ID(
_Pragma("push_macro(\"DEP_WANT_Y\")")
)
#undef DEP_WANT_Y
#pragma pop_macro("DEP_WANT_Y")
#ifndef DEP_WANT_Y
#include "y.h"
#endif
namespace dep_ns { void take(int); }
