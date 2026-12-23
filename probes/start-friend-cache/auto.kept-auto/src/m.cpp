#include "d.h"
namespace legacy { struct E : B { int v; }; }
int h(auto t) requires (requires { hit(t); }) { return 0; }
int x = h(legacy::E{});
struct Later { };
int zz = sizeof(K<int>) > 0;
int main() { return sizeof(au<Later>()) == 4 ? 7 : 50; }
