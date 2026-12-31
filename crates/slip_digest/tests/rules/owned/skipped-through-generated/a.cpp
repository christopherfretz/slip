#define NS legacy
#include "own.h"
#include "gen.inc"
#include "dep.h"
int use(legacy::KeptOwned* p) { return p->v; }
