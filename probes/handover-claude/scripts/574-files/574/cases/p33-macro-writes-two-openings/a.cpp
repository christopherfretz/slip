#include "dep/dep.h"
#define TWO namespace legacy { int f() { return 0; } static_assert(true); } namespace legacy { static_assert(true); }
TWO
// apart
// apart
namespace legacy { int elsewhere() { return 0; } }
int main() { return 0; }
