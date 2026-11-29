#define NS acme
#include "y.h"
#include "dep_cfg.h"
#undef DEP_WANT_Y
#define DEP_WANT_Y 2
#undef DEP_WANT_Y
#define DEP_WANT_Y 3
#undef DEP_WANT_Y
#include "dep.h"
int u(acme::CondY* p) { return p->v; }
