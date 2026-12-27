#include "dep/dep.h"
#define TWO static_assert(true); static_assert(true);
namespace legacy { int f() { return 0; } TWO }
// apart
// apart
namespace legacy { TWO }
// apart
// apart
namespace legacy { int elsewhere() { return 0; } }
int main() { return 0; }
