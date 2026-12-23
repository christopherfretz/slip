#include "d.h"
namespace legacy { struct E : B { int v; }; }
template <class T> struct G { G(T) requires (requires { hit(T{}); }) { } };
using X = decltype(G(legacy::E{}));
int *pa = &St<int>::v; int *pb = &St<long>::v; int zz = sizeof(K<int>);
int main() { return n; }
