#define NS legacy
#include "y.h"
#include "dep_push.h"
#pragma pop_macro("DEP_V")
#include "dep_redef.h"
#include "dep_pop.h"
#include "dep.h"
int u(legacy::CondY* p) { return p->v; }
