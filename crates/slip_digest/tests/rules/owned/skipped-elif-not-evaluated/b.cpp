#define NS acme
#include "x.h"
#include "y.h"
#include "dep.h"
int u(acme::CondY* p) { return p->v + xns::ok(); }
