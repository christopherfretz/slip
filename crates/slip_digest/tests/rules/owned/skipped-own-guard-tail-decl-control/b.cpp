#define NS acme
#include "own.h"
#include "dep.h"
int u(acme::T* p) { return p->v + xns::own_tail(); }
