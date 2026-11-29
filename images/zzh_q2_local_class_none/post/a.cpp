#include "x.h"
int f(acme::Y &y, acme::Z &z) { return y.v + z.v + acme::g3(); }
namespace acme {
struct Mine {};
}
acme::Mine gm;
