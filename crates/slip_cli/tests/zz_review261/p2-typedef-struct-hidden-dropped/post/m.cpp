#include "d.h"
namespace acme { typedef struct { int f(); } T; }
int acme::T::f() { return 1; }
namespace acme { int mine() { return T().f(); } }
using namespace legacy;
using namespace acme;
int u() { return mine() + abs2(1); }
