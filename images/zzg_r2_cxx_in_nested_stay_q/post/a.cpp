#include "x.h"
int f(acme::d::Y &y, legacy::d::Q &q) { return y.v + q.v; }
int fa(acme::d::A &a) { return a.v; }
int fz(acme::Z &z) { return z.v; }
namespace acme {
struct Mine {};
}
acme::Mine gm;
