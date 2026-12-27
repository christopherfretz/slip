#include "dep/dep.h"
namespace legacy { enum E : decltype(DEPK()); }
int main() { return 0; }
// apart
// apart
namespace legacy { int unrelated() { return 0; } }
