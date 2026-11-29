#define NS legacy
#include "own.h"
#define OWN_DONE 1
#include "dep.h"
int u(legacy::T* p) { return p->v + xns::own_tail(); }
