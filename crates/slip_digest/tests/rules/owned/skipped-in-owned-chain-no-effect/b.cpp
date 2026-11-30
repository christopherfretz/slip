#define POST 1
#include "own.h"
#include "own_guarded.h"
#include "own_inc.h"
#include "dep.h"
int use(acme::OwnedA* a, acme::OwnedB* b) { return a->v + b->v; }
