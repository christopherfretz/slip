#include "x.h"
int f(acme::Y &y, acme::Q &q) { return y.v + q.v; }
int fa(acme::A &a) { return a.v; }
int fz(legacy::Z &z) { return z.v; }
namespace acme {
struct Mine {};
}
acme::Mine gm;
