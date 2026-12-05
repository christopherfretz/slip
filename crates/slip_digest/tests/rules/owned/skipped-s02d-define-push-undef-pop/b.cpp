#define NS acme
#include "y.h"
#include "dep_cfg.h"
#undef DEP_WANT_Y
#define DEP_WANT_Y 1
#pragma push_macro("DEP_WANT_Y")
#undef DEP_WANT_Y
#define DEP_WANT_Y 1
#undef DEP_WANT_Y
#include "dep.h"
int u(acme::CondY* p) { return p->v; }
