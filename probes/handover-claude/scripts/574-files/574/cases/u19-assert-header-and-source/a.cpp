#include "dep/dep.h"
#include "h1.h"
namespace legacy { int f() { return DEPK(); } static_assert(true); }
int main() { return 0; }
