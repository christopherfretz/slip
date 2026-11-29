#include "x.h"
int f(legacy::Z &z) { return z.v + acme::P<int>{}.v; }
namespace acme {
struct Mine {};
}
acme::Mine gm;
