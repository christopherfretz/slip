#pragma once
#include "own/hook.h"
#if __has_include(OWN_S(own/x/OWN_NS.h))
#line 90
#else
#line 1
#endif
inline int l(int v = __builtin_LINE()) { return v; }
inline int z() { return l(); }
