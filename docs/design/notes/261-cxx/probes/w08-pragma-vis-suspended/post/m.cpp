#include "d.h"
#pragma GCC visibility push(hidden)
namespace acme __attribute__((visibility("default"))) { int mine() { return 1; } }
#pragma GCC visibility pop
int u() { return acme::mine(); }
