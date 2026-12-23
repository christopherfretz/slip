#include "dep/dep.h"
namespace ext { enum E { a = 4 }; }
namespace legacy { int u() { return static_cast<int>(ext::a); } }
// apart
// apart
namespace legacy { int k() { return 0; } }
int main() { return static_cast<int>(legacy::u() + legacy::k()); }
