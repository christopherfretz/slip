#include "dep/dep.h"
namespace legacy { inline int pick(int) { return 5; } }
#define BODY(N) namespace legacy { } int N::f() { return 4 + PICK(); }
namespace legacy { int f(); }
BODY(legacy)
int main() { return legacy::f(); }
namespace legacy { int unrelated() { return 0; } }
