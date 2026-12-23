#include "d.h"
namespace legacy { struct E : B { int v; }; }
struct R { int v; R(auto t) requires (requires { hit(t); }) : v(0) { } };
R x{legacy::E{}};
int *pa = &St<int>::v; int *pb = &St<long>::v; int zz = sizeof(K<int>);
int main() { return n; }
