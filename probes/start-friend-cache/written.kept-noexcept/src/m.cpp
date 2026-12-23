#include "d.h"
namespace legacy { struct E : B { int v; }; }
template <class T> int h(T t) requires (requires { hit(t); }) { return 0; }
int x = h(legacy::E{});
struct Later { };
int zz = sizeof(K<int>) > 0;
int main() { return noexcept(ne<Later>()) ? 7 : 50; }
