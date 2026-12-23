#include "d.h"
namespace legacy { struct E : B { int v; }; }
int x = S<legacy::E>().h(1);
extern int late; int look() { return late; }
int early = look();
int late = flag(Tag{});
int z = sizeof(Inj<int>);
int main() { return early == 0 ? 7 : 50; }
