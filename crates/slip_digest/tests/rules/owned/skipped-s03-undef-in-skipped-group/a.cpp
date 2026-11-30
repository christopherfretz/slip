#define NS legacy
#include "y.h"
#include "dep_cfg.h"
#if 0
#undef DEP_WANT_Y
#endif
#include "dep.h"
int u(legacy::CondY* p) { return p->v; }
