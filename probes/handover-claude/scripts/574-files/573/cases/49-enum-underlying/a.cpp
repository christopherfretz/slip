#include "dep/dep.h"
namespace legacy { enum E : decltype([](auto *p) { return p->B::k(); }(static_cast<S *>(nullptr))) { e = 4 }; }
int main() { return legacy::e; }
// apart
// apart
namespace legacy { int unrelated() { return 0; } }
