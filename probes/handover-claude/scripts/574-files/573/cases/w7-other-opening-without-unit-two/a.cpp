#include "dep/dep.h"
namespace legacy { int f() { return 0; } static_assert(DEPK() == 4); }
// apart
namespace legacy { using enum RE; }
int main() { return 0; }
// apart
// apart
namespace legacy { int unrelated() { return 0; } }
