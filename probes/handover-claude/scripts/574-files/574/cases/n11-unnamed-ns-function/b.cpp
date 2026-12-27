#include "dep/dep.h"
namespace legacy { namespace { int e() { return B::k(); } } int g() { return e(); } }
// apart
// apart
namespace legacy { int elsewhere() { return 0; } }
