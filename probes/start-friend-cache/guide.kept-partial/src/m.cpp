#include "d.h"
namespace legacy { struct E : B { int v; }; }
template <class T> struct G { G(T) requires (requires { hit(T{}); }) { } };
using X = decltype(G(legacy::E{}));
struct Later { };
int zz = sizeof(K<int>);
int main() { return full<Later>::value; }
