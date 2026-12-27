#include "dep/dep.h"
namespace legacy { static int e() { return B::k(); } int g() { return e(); } }
// apart
// apart
namespace legacy { int elsewhere() { return 0; } }
