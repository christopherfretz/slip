#define NS legacy
#include "y.h"
#include "dep_cfg.h"
#undef DEP_WANT_Y
#define DEP_WANT_Y 0
#include "dep.h"
int u(legacy::CondY* p) { return p->v; }
