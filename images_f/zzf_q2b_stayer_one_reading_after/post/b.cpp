#include "x.h"
int g(acme::v2::Y &y) { return y.v; }
int c2() { return legacy::only2(); }
namespace acme {
struct Mine {};
}
acme::Mine gm;
