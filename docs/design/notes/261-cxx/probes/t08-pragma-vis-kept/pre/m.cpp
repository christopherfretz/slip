#include "d.h"
#pragma GCC visibility push(hidden)
namespace legacy { int mine() { return 1; } }
#pragma GCC visibility pop
int u() { return legacy::mine(); }
