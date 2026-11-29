#define OWN_CFG 1
#define NS acme
#include "y.h"
#ifdef OWN_CFG
#include "dep_cfg.h"
#endif
#include "dep.h"
int u(acme::CondY* p) { return p->v; }
