#pragma once
#include "dep/n.h"
namespace NSNAME {
#ifdef A
inline int s() { return 0; }
#else
inline int m() { return 1; }
#endif
}
