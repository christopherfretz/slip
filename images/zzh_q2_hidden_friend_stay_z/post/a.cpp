#include "x.h"
int f(acme::Y &y, legacy::Z &z) { return y.v + z.v + ff(acme::C{}); }
namespace acme {
struct Mine {};
}
acme::Mine gm;
