#include "d.h"
namespace acme { struct E { int v; }; }
int x = acme::E{} + 1;
extern int late; int look() { return late; }
int early = look();
int late = flag(Tag{});
int z = sizeof(Inj<int>);
int main() { return early == 0 ? 7 : 50; }
