#define NS legacy
#include "x.h"
#include "y.h"
#include "dep.h"
int u(legacy::CondY* p) { return p->v + xns::ok(); }
