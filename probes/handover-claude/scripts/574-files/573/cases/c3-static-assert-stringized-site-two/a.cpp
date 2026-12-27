#include "dep/dep.h"
#define STR(x) (#x[0] ? (x) : 0)
namespace legacy { static_assert(STR(B::k()) == 4); }
int main() { return 0; }
// apart
// apart
namespace legacy { int unrelated() { return 0; } }
