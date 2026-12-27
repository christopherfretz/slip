#include "dep/dep.h"
namespace legacy { static_assert(B::k() == 4); }
int main() { return 0; }
// apart
// apart
namespace legacy { int unrelated() { return 0; } }
