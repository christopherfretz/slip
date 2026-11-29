#include "x.h"
int f(acme::Y &y, legacy::Z &z) { return y.v + z.v + acme::P{1}.v; }
namespace acme {
struct Mine {};
}
acme::Mine gm;
