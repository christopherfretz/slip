#include "x.h"
int f(legacy::d::Y &y, legacy::d::Q &q) { return y.v + q.v; }
int fa(legacy::d::A &a) { return a.v; }
int fz(legacy::Z &z) { return z.v; }
namespace acme {
struct Mine {};
}
acme::Mine gm;
