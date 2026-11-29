#define NS legacy
#include "y.h"
#include "dep_cfg.h"
#include "dep_mid.h"
#undef DEP_WANT_Y
#include "dep_end.h"
#include "dep.h"
int u(legacy::CondY* p) { return p->v; }
