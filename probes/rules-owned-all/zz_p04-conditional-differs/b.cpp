#define POST 1
#include "x.h"
#include "y.h"
#include "dep.h"
void use(acme::CondY* p) { dep_ns::take(p->v); }
