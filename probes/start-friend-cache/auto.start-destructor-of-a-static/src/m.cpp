#include "d.h"
namespace legacy { struct E : B { int v; }; }
int h(auto t) requires (requires { hit(t); }) { return 0; }
int x = h(legacy::E{});
D<long> *pb = &St<long>::v; D<int> *pa = &St<int>::v; int zz = sizeof(K<int>);
int main() { return 0; }
