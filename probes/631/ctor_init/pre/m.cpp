#include "d.h"
namespace legacy { struct E { int v; }; }
int x = legacy::E{} + 1;
extern int late; int look() { return late; }
int early = look();
int late = flag(Tag{});
int z = sizeof(Inj<int>);
int main() { return early == 0 ? 7 : 50; }
