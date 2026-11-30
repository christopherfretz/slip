#define NS legacy
#include "own.h"
#include "dep.h"
void use(legacy::NonMiGuarded* p) { dep_ns::take(p->v); }
