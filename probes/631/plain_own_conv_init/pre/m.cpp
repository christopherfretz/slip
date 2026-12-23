#include "d.h"
namespace legacy { struct E { int v; }; template <class T> concept C = requires (T t) { hit(t); }; }
static_assert(!legacy::C<legacy::E>);
extern int late; int look() { return late; }
int early = look();
int late = flag(Tag{});
int z = sizeof(Inj<int>);
int main() { return early == 0 ? 7 : 50; }
