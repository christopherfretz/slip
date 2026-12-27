#include "dep/dep.h"
#include "h1.h"
namespace legacy { template <> int t<4>(); int g() { return t<4>(); } }
// apart
// apart
namespace legacy { int elsewhere() { return 0; } }
