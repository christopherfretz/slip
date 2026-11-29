#define NS acme
#include "y.h"
#pragma push_macro("DEP_WANT_Y")
#include "dep_mid.h"
#pragma pop_macro("DEP_WANT_Y")
#include "dep_end.h"
#include "dep.h"
int u(acme::CondY* p) { return p->v; }
