#include "d.h"
namespace acme { struct E : B { int v; }; }
constexpr int x = V<acme::E>::l(acme::E{});
extern int late; int look() { return late; }
int early = look();
int late = flag(Tag{});
int z = sizeof(Inj<acme::E>);
int main() { return early == 0 ? 7 : 50; }
