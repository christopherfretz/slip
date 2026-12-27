#include "dep/dep.h"
namespace legacy { static_assert([](auto *p) { return p->B::k(); }(static_cast<S *>(nullptr)) == 4); }
int main() { return 0; }
// apart
// apart
namespace legacy { int unrelated() { return 0; } }
