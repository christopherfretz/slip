#define NS acme
#include "z.h"
#include "x.h"
#include "dep.h"
int use(acme::TransitiveY* y, acme::ChainedZ* z) { return y->v + z->v; }
