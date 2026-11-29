#include "x.h"
int f(acme::Y &y) { return y.v + legacy::w(); }
int fz(legacy::Z &z) { return z.v; }
namespace acme {
struct Mine {};
}
acme::Mine gm;
