#include "x.h"
int f(legacy::Y &y, legacy::Q &q, acme::A &a, acme::Z &z) { return y.v + q.v + a.v + z.v; }
namespace acme {
struct Mine {};
}
acme::Mine gm;
