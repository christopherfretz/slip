#include "d.h"
namespace legacy { struct E : B { int v; }; }
int h(auto t) requires (requires { hit(t); }) { return 0; }
int x = h(legacy::E{});
struct Later { };
int main() { return sizeof(K<int>); }
