#include "x.h"
int f(acme::detail::D &d, acme::detail::E &e, legacy::A &a, acme::Z &z) { return d.v + e.v + a.v + z.v; }
namespace acme {
struct Mine {};
}
acme::Mine gm;
