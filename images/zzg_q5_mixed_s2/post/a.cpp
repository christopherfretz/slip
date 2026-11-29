#include "x.h"
int f(acme::Y &y) { return y.v + legacy::w(); }
int fz(acme::Z &z) { return z.v; }
namespace acme {
struct Mine {};
}
acme::Mine gm;
