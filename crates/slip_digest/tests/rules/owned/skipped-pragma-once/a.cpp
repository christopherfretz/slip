#define NS legacy
#include "own.h"
#include "dep.h"
void use(legacy::OnceType* p) { dep_ns::take(p->v); }
