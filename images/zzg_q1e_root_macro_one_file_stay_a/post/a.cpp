#include "x.h"
int f(legacy::Y &y) { return y.v + legacy::w(); }
int fa(legacy::A &a) { return a.v; }
namespace acme {
struct Mine {};
}
acme::Mine gm;
