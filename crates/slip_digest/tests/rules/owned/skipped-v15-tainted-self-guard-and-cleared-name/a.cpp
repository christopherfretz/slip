#define NS legacy
#include "own.h"
#include "dep_cfg.h"
#undef DEP_WANT_Y
#include "dep.h"
int u(legacy::CondY* p) { return p->v; }
