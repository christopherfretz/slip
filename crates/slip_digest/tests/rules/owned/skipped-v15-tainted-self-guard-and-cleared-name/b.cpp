#define NS acme
#include "own.h"
#include "dep_cfg.h"
#undef DEP_WANT_Y
#include "dep.h"
int u(acme::CondY* p) { return p->v; }
