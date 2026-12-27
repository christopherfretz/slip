#include "dep/dep.h"
namespace legacy { alignas(DEPK()) int v; }
int main() { return 0; }
// apart
// apart
namespace legacy { int unrelated() { return 0; } }
