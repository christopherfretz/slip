#define NS acme
#include "y.h"
#define OWN_POP _Pragma("pop_macro(\"DEP_WANT_Y\")")
#pragma push_macro("DEP_WANT_Y")
#include "dep_cfg.h"
OWN_POP
#include "dep.h"
int u(acme::CondY* p) { return p->v; }
