#include "d.h"
namespace legacy { struct E : B { int v; }; }
int h(auto t) requires (!requires { hit(t).nope; }) { return 0; }
int x = h(legacy::E{});
int *pa = &St<int>::v; int *pb = &St<long>::v; int zz = sizeof(K<int>);
int main() { return n; }
