#include "dep/dep.h"
namespace legacy { struct X {}; }
// apart
// apart
namespace legacy { int f() { return DEPK(); } static_assert(sizeof(X) == 1); }
int main() { return 0; }
