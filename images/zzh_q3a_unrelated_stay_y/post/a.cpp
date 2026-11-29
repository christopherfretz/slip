#include "x.h"
int f(legacy::Y &y, acme::Z &z) { return y.v + z.v + other::O{}.v + std2::s() + anon(); }
namespace acme {
struct Mine {};
}
acme::Mine gm;
