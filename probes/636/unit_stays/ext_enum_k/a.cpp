#include "dep/dep.h"
namespace ext { enum class E { a = 4 }; using enum E; }
namespace legacy { int u() { return static_cast<int>(ext::a); } }
// apart
// apart
namespace legacy { int k() { return 0; } }
int main() { return static_cast<int>(legacy::u() + legacy::k()); }
