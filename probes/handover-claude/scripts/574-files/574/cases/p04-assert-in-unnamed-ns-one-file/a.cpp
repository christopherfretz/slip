#include "dep/dep.h"
namespace legacy { int f() { return 0; } namespace { static_assert(true); } }
// apart
// apart
namespace legacy { namespace { static_assert(true); } }
// apart
// apart
namespace legacy { int elsewhere() { return 0; } }
int main() { return 0; }
