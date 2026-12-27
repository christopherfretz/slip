#include "dep/dep.h"
namespace legacy { struct X {}; }
// apart
// apart
namespace legacy { static_assert(sizeof(X) == 1); }
// apart
// apart
namespace legacy { int elsewhere() { return 0; } }
