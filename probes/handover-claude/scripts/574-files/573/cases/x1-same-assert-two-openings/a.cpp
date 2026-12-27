#include "dep/dep.h"
namespace legacy { static_assert(DEPK() == 4); }
// apart
namespace legacy { static_assert(DEPK() == 4); }
int main() { return 0; }
// apart
// apart
namespace legacy { int unrelated() { return 0; } }
