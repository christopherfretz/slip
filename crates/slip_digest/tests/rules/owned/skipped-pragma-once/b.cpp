#define POST 1
#include "own.h"
#include "dep.h"
void use(acme::OnceType* p) { dep_ns::take(p->v); }
