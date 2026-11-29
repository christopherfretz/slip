#define NS legacy
#include "own.h"
#include "dep.h"
void use(legacy::Guarded* p) { dep_ns::take(p->v); }
