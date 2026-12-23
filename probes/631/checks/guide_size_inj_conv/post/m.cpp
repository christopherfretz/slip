#include "d.h"
namespace acme { struct E : B { int v; }; }
using X = decltype(G(acme::E{}));
extern int late; int look() { return late; }
int early = look();
int late = flag(Tag{});
int z = sizeof(Inj<int>);
int main() { return early == 0 ? 7 : 50; }
