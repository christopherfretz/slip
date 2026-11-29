#define NS legacy
#include "y.h"
#pragma push_macro("DEP_WANT_Y")
#include "dep_mid.h"
#pragma pop_macro("DEP_WANT_Y")
#include "dep_end.h"
#include "dep.h"
int u(legacy::CondY* p) { return p->v; }
