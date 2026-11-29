#define NS legacy
#include "y.h"
#include "dep_cfg.h"
#undef DEP_WANT_Y
#pragma push_macro("DEP_WANT_Y")
#define DEP_WANT_Y 2
#pragma pop_macro("DEP_WANT_Y")
#include "dep.h"
int u(legacy::CondY* p) { return p->v; }
