#include "dep/dep.h"
namespace legacy { struct P { int a, b; }; auto [x, y] = P{DEPK(), 1}; }
int main() { return 0; }
// apart
// apart
namespace legacy { int unrelated() { return 0; } }
