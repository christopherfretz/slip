#include "dep/dep.h"
namespace legacy { int f() { return 0; } consteval { static_assert(true); } }
// apart
// apart
namespace legacy { consteval { static_assert(true); } }
// apart
// apart
namespace legacy { int elsewhere() { return 0; } }
int main() { return 0; }
