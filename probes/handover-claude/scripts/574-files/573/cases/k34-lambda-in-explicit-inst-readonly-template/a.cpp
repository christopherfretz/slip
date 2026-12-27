#include "dep/dep.h"
namespace legacy { template struct DQ<[](auto *p) { return p->B::k(); }(static_cast<S *>(nullptr))>; }
int main() { return 0; }
// apart
// apart
namespace legacy { int unrelated() { return 0; } }
