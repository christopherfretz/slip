#include "x.h"
int f(legacy::detail::D &d, legacy::detail::E &e, acme::A &a, acme::Z &z) { return d.v + e.v + a.v + z.v; }
namespace acme {
struct Mine {};
}
acme::Mine gm;
