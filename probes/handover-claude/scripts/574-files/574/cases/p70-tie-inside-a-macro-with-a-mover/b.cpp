#include "dep/dep.h"
#define BOTH static_assert(true); int g() { return 0; }
namespace legacy { BOTH }
// apart
// apart
namespace legacy { int elsewhere() { return 0; } }
