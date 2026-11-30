#define NS legacy
#include "y.h"
#define HANDLE(n) case n:
int sw(int k) { switch (k) {
#include "dep.def"
return 1; } return 0; }
int u(legacy::CondY* p) { return p->v; }
