#include "dep/dep.h"
namespace legacy { template <> struct DQ<DEPK()> { static constexpr int v = 4; }; }
int main() { return 0; }
// apart
// apart
namespace legacy { int unrelated() { return 0; } }
