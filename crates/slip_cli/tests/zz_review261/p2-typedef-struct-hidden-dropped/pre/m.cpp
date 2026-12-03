#include "d.h"
namespace legacy __attribute__((visibility("hidden"))) { typedef struct { int f(); } T; }
int legacy::T::f() { return 1; }
namespace legacy { int mine() { return T().f(); } }
using namespace legacy;
int u() { return mine() + abs2(1); }
