#define NS acme
#include "own.h"
#include "dep.h"
int u(acme::ViaOwnedMid* p) { return p->v; }
