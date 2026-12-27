#include "dep/dep.h"
namespace legacy { struct C { int m(); }; int C::m() { return 4; } }
namespace legacy { int elsewhere() { return 0; } }
