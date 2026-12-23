#include "d.h"
namespace legacy { struct E : B { int v; }; }
struct R { int v; R(auto t) requires (requires { hit(t); }) : v(0) { } };
R x{legacy::E{}};
extern int late; int look() { return late; }
int early = look();
int late = flag(Tag{});
int z = sizeof(K<int>);
int main() { return early == 0 ? 7 : 50; }
