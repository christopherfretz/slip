#include "x.h"
int h(acme::v2::Y &y) { return y.v; }
int hz(acme::v2::Z &z) { return z.v; }
namespace acme {
struct Mine {};
}
acme::Mine gm;
