#pragma once
#include "dep/ns.h"
#ifdef A
DEP_BEGIN_NS
#else
namespace legacy {
#endif
inline int m() { return 1; }
}
