#include "x.h"
int f(acme::Y &y, acme::Z &z) { return y.v + z.v + legacy::I{}.v; }
namespace acme {
struct Mine {};
}
acme::Mine gm;
