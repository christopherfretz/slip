#include "x.h"
int f(acme::Y &y, legacy::Z &z) { return y.v + z.v + int(acme::E::e1) + int(acme::EC::c1); }
namespace acme {
struct Mine {};
}
acme::Mine gm;
