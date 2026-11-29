#include "x.h"
int f(legacy::Y &y, acme::Z &z) { return y.v + z.v + acme::g2(); }
namespace acme {
struct Mine {};
}
acme::Mine gm;
