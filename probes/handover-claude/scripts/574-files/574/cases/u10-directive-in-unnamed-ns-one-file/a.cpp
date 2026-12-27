#include "dep/dep.h"
namespace legacy { int f() { return DEPK(); } namespace { using namespace detail; } }
// apart
// apart
namespace legacy { namespace { using namespace detail; } }
// apart
// apart
namespace legacy { int elsewhere() { return 0; } }
int main() { return 0; }
