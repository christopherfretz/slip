#include "x.h"
#include "y.h"
#include "dep.h"
void use(legacy::CondY* p) { dep_ns::take(p->v); }
