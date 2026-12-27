#include "dep/dep.h"
namespace legacy { int f() { return DEPK(); }
static_assert(DEPK() == 4);
int g() { return 0; } }
int main() { return 0; }
// apart
// apart
namespace legacy { int unrelated() { return 0; } }
