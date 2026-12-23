#include "dep/dep.h"
namespace ext { enum class E { a = 4 }; using enum E; }
namespace legacy { int u() { return static_cast<int>(ext::a); } }
int main() { return static_cast<int>(legacy::u()); }
