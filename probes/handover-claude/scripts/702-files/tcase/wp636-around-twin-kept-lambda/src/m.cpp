#include "dep/dep.h"
namespace legacy { inline int pick(int) { return 5; } }
#define UE(x) using FE::x;
namespace legacy { inline auto make = [] { enum E { a = 4 }; return a; }; using FE = decltype(make()); }
namespace legacy { UE(a) }
namespace legacy { inline int g() { return static_cast<int>(a) + PICK(); } }
int main() { return legacy::g(); }
namespace legacy { int unrelated() { return 0; } }
