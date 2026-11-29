#include "dep/ns.h"
DEP_BEGIN_NS
inline int m() { return 1; }
#ifdef NEVER
inline int n() { return 2; }
#endif
DEP_END_NS
