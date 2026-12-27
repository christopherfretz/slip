#include "dep/dep.h"
namespace legacy {
int f() { return 0; }
#include "x.inc"
}
// apart
// apart
namespace legacy {
#include "x.inc"
}
// apart
// apart
namespace legacy { int elsewhere() { return 0; } }
int main() { return 0; }
