#include "x.h"
int h(legacy::v2::Y &y) { return y.v; }
int hz(legacy::v2::Z &z) { return z.v; }
namespace acme {
struct Mine {};
}
acme::Mine gm;
