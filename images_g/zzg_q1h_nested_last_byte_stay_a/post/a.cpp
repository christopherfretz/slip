#include "x.h"
int f(acme::v2::Y &y) { return y.v + legacy::v2::w(); }
int fa(legacy::A &a) { return a.v; }
namespace acme {
struct Mine {};
}
acme::Mine gm;
