#include "d.h"
namespace legacy { struct E : B { int v; }; }
int h(auto t) requires (requires { hit(t); }) { return 0; }
int x = h(legacy::E{});
void (*pa)() = &reg<int>; void (*pb)() = &reg<long>; int zz = sizeof(K<int>);
int main() { return n; }
