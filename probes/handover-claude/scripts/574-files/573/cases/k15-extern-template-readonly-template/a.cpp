#include "dep/dep.h"
namespace legacy { extern template struct DQ<DEPK()>; }
int main() { return 0; }
// apart
// apart
namespace legacy { int unrelated() { return 0; } }
