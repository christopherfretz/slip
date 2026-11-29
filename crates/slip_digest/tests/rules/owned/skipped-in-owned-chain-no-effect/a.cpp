#include "own.h"
#include "own_guarded.h"
#include "own_inc.h"
#include "dep.h"
int use(legacy::OwnedA* a, legacy::OwnedB* b) { return a->v + b->v; }
