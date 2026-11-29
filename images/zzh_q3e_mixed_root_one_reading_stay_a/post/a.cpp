#include "x.h"
int f(legacy::detail::Y &y, legacy::A &a, acme::B &b) { return y.v + a.v + b.v; }
namespace acme {
struct Mine {};
}
acme::Mine gm;
