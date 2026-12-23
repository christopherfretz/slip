#include "d.h"
namespace legacy { struct E : B { int v; }; }
template <class T> int h(T t) requires (requires { hit(t); }) { return 0; }
int x = h(legacy::E{});
int *pa = &St<int>::v; int *pb = &St<long>::v; int zz = sizeof(K<int>);
int main() { return n; }
