#include "x.h"
int f(acme::Y &y, acme::Q &q, legacy::A &a, acme::Z &z) { return y.v + q.v + a.v + z.v; }
namespace acme {
struct Mine {};
}
acme::Mine gm;
