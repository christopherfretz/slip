#define NS legacy
#include "own.h"
#include "dep.h"
int u(legacy::T* p) { return p->v + xns::own_tail(); }
