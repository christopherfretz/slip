#define NS acme
#include "own.h"
#define OWN_DONE 1
#include "dep.h"
int u(acme::T* p) { return p->v + xns::own_tail(); }
