#include "dep/dep.h"
namespace legacy { int f() { return DEPK(); } static_assert(B::k() == 4); }
int main() { return 0; }
