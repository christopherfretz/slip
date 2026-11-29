#include "x.h"
#define O
#include "x.h"
int f(acme::Y &y, other::legacy::Y &oy) { return y.v + oy.v; }
namespace acme {
struct Mine {};
}
acme::Mine gm;
