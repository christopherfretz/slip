#include "x.h"
int g(acme::v2::Y &y) { return y.v; }
int gz(legacy::Z &z) { return z.v; }
namespace acme {
struct Mine {};
}
acme::Mine gm;
