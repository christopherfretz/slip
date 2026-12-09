// One written argument token, two landings, two entities.
//   BOTH(v): f1 finds L::v (1), f2 finds L::inner::v (2).
// Any single respelling of the written token binds both landings to one entity:
// compiles both ways, a value changes. A site whose landings do not agree is refused.
namespace L { int v = 1; namespace inner { int v = 2; } }
#define BOTH(x) namespace L { int f1() { return x; } namespace inner { int f2() { return x; } } }
#ifdef EDITED
BOTH(::L::v)
#else
BOTH(v)
#endif
int main() { return L::f1() * 10 + L::inner::f2() == 12 ? 0 : 1; }
