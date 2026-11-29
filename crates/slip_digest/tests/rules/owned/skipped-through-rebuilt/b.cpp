#define NS acme
#include "own.h"
#include "gen.inc"
#include "dep.h"
int use(acme::RebuiltKeptOwned* p) { return p->v; }
