#include "x.h"
int f(legacy::v2::Y &y) { return y.v + legacy::w(); }
int fa(legacy::A &a) { return a.v; }
int fb(acme::B &b) { return b.v; }
namespace acme {
struct Mine {};
}
acme::Mine gm;
