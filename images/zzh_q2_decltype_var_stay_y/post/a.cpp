#include "x.h"
int f(legacy::Y &y, acme::Z &z) { return y.v + z.v + acme::dj; }
namespace acme {
struct Mine {};
}
acme::Mine gm;
