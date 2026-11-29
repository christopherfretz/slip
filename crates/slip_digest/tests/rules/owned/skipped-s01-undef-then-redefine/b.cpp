#define NS acme
#include "y.h"
#include "dep_cfg.h"
#undef DEP_WANT_Y
#define DEP_WANT_Y 0
#include "dep.h"
int u(acme::CondY* p) { return p->v; }
