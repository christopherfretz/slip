#include "dep/dep.h"
namespace legacy { int f() { return DEPK(); } namespace { static_assert(true); } }
int main() { return 0; }
