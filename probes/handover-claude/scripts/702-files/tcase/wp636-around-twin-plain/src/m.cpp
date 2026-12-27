#include "dep/dep.h"
namespace legacy { inline int pick(int) { return 5; } }
namespace ext { enum E { a = 4 }; }
namespace legacy { int u() { return static_cast<int>(ext::a) + PICK(); } }
int main() { return legacy::u(); }
namespace legacy { int unrelated() { return 0; } }
