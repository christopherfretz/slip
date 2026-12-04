#include "d.h"
LEGACY_BEGIN int mine() { return 1; } LEGACY_END
using namespace legacy;
int u() { return mine() + abs2(1); }
