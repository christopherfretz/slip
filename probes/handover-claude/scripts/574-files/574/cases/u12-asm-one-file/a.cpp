#include "dep/dep.h"
namespace legacy { int f() { return DEPK(); } asm(""); }
// apart
// apart
namespace legacy { asm(""); }
// apart
// apart
namespace legacy { int elsewhere() { return 0; } }
int main() { return 0; }
