#define POST 1
#include "own.h"
#include "dep.h"
void use(acme::NonMiGuarded* p) { dep_ns::take(p->v); }
