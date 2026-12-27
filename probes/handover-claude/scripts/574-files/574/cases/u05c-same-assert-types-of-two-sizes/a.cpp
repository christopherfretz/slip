#include "dep/dep.h"
namespace legacy { namespace { struct T { int a; }; } }
// apart
// apart
namespace legacy { int f() { return DEPK(); } static_assert(sizeof(T) < 9); }
int main() { return 0; }
