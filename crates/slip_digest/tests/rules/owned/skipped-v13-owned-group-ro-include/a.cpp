#define OWN_CFG 1
#define NS legacy
#include "y.h"
#ifdef OWN_CFG
#include "dep_cfg.h"
#endif
#include "dep.h"
int u(legacy::CondY* p) { return p->v; }
