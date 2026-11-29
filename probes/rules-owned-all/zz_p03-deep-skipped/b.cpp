#define POST 1
#include "w.h"
#include "y.h"
#include "x.h"
#include "dep.h"
void use(acme::DeepW* p) { dep_ns::take(p->v); }
