#pragma once
#include "dep/ns.h"
DEP_BEGIN_NS
#ifdef A
inline int s() { return 0; }
#endif
inline int m() { return 1; }
DEP_END_NS
