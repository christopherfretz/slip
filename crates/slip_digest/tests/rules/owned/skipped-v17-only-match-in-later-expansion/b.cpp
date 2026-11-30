#include "flag.h"
#include "dep.h"
#define DECLARE(ns) namespace ns { struct CondY { int v; }; }
DECLARE(acme)
int u(acme::CondY* p) { return p->v; }
