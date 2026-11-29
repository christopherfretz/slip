#pragma once
#include "dep/ns.h"
DEP_BEGIN_NS
#ifdef A
inline int m1() { return 1; }
#else
inline int m2() { return 2; }
#endif
DEP_END_NS
