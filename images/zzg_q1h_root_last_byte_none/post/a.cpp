#include "x.h"
int f(acme::Y &y) { return y.v + legacy::w(); }
int fa(acme::A &a) { return a.v; }
namespace acme {
struct Mine {};
}
acme::Mine gm;
