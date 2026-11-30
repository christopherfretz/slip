#define NS acme
#include "y.h"
#include "dep_cfg.h"
#pragma push_macro("DEP_WANT_Y")
#undef DEP_WANT_Y
#pragma push_macro("DEP_WANT_Y")
#pragma pop_macro("DEP_WANT_Y")
#include "dep.h"
int u(acme::CondY* p) { return p->v; }
