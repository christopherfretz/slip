#include "x.h"
int f(acme::Z &z) { return z.v + legacy::P<int>{}.v; }
namespace acme {
struct Mine {};
}
acme::Mine gm;
