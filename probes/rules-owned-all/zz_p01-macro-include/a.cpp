#include "own.h"
#include "dep.h"
void use(legacy::MacT* p) { dep_ns::take(p->v); }
