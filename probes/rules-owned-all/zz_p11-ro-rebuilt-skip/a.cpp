#include "own.h"
#include "dep.h"
void use(legacy::RbT* p) { dep_ns::take(p->v); }
