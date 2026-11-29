#include "own.h"
#include "dep.h"
void use(legacy::MacG* p) { dep_ns::take(p->v); }
