#define NS acme
#include "own.h"
#include "dep.h"
void use(acme::OnceType* p) { dep_ns::take(p->v); }
