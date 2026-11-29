#include "own.h"
#include "dep.h"
void use(legacy::HasT* p) { dep_ns::take(p->v); }
