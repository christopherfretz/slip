#include "x.h"
int f(legacy::Y &y) { return y.v + legacy::w(); }
int fa(acme::A &a) { return a.v; }
int fz(acme::Z &z) { return z.v; }
namespace acme {
struct Mine {};
}
acme::Mine gm;
