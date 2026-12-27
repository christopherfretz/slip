#include "dep/dep.h"
namespace legacy { static_assert(DEPK() == 4); static_assert(true); }
int main() { return 0; }
// apart
// apart
namespace legacy { int unrelated() { return 0; } }
