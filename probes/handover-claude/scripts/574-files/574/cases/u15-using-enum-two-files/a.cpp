#include "dep/dep.h"
namespace legacy { enum class E { r }; }
// apart
// apart
namespace legacy { int f() { return DEPK(); } using enum E; }
int main() { return 0; }
