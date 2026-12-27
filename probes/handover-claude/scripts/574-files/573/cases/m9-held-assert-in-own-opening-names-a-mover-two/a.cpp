#include "dep/dep.h"
namespace legacy { struct X {}; }
namespace legacy { static_assert(DEPK() == 4 && sizeof(X) == 1); }
int main() { return 0; }
// apart
// apart
namespace legacy { int unrelated() { return 0; } }
