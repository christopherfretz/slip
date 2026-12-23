#include "d.h"
namespace legacy { struct E : B { int v; }; }
struct R { int v; R(auto t) requires (requires { hit(t); }) : v(0) { } };
R x{legacy::E{}};
struct Later { };
int zz = sizeof(K<int>);
int main() { return full<Later>::value; }
