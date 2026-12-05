#define DEP_HAS_Y Y_H
#if DEP_HAS_Y
#pragma push_macro("DEP_WANT_Y")
#endif
#undef DEP_WANT_Y
#pragma pop_macro("DEP_WANT_Y")
#ifndef DEP_WANT_Y
#include "y.h"
#endif
namespace dep_ns { void take(int); }
