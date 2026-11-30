#pragma push_macro("DEP_WANT_Y")
#undef DEP_WANT_Y
#ifdef Y_H
#pragma pop_macro("DEP_WANT_Y")
#endif
#ifndef DEP_WANT_Y
#include "y.h"
#endif
namespace dep_ns { void take(int); }
