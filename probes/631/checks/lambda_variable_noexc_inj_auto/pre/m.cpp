#include "d.h"
namespace legacy { struct E : B { int v; }; }
constexpr int x = V<legacy::E>::l(legacy::E{});
extern int late; int look() { return late; }
int early = look();
int late = flag(Tag{});
int z = sizeof(Inj<legacy::E>);
int main() { return early == 0 ? 7 : 50; }
