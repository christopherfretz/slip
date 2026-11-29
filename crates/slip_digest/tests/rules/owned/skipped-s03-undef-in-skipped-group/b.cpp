#define NS acme
#include "y.h"
#include "dep_cfg.h"
#if 0
#undef DEP_WANT_Y
#endif
#include "dep.h"
int u(acme::CondY* p) { return p->v; }
