#include "d.h"
namespace legacy { struct E : B { int v; }; }
int h(auto t) requires (!requires { hit(t).nope; }) { return 0; }
int x = h(legacy::E{});
extern int late; int look() { return late; }
int early = look();
int late = flag(Tag{});
int z = sizeof(K<int>);
int main() { return early == 0 ? 7 : 50; }
