#include "dep/dep.h"
namespace legacy { enum E : decltype([](auto *p) { return p->B::k(); }(static_cast<S *>(nullptr))) { e = 4 }; }
int main() { return 0; }
// apart
// apart
namespace legacy { int unrelated() { return 0; } }
