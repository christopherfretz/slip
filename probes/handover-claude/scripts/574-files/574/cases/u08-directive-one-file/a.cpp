#include "dep/dep.h"
namespace legacy { int f() { return DEPK(); } using namespace detail; }
// apart
// apart
namespace legacy { using namespace detail; }
// apart
// apart
namespace legacy { int elsewhere() { return 0; } }
int main() { return 0; }
