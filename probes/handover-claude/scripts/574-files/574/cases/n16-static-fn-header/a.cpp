#include "dep/dep.h"
#include "h1.h"
namespace legacy { int f() { return DEPK() + e() - 4; } }
int main() { return legacy::f(); }
