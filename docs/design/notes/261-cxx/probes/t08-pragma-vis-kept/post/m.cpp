#include "d.h"
#pragma GCC visibility push(hidden)
namespace acme { int mine() { return 1; } }
#pragma GCC visibility pop
int u() { return acme::mine(); }
