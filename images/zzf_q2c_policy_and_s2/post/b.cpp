#include "x.h"
int g(acme::v2::Y &y) { return y.v; }
int gp(legacy::P &p) { return p.v + legacy::s2(); }
namespace acme {
struct Mine {};
}
acme::Mine gm;
