#define NS acme
#include "own.h"
#include "gen.inc"
#include "dep.h"
int use(acme::KeptOwned* p) { return p->v; }
