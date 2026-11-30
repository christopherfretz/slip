#include "flag.h"
#include "dep.h"
#define DECLARE(ns) namespace ns { struct CondY { int v; }; }
DECLARE(legacy)
int u(legacy::CondY* p) { return p->v; }
