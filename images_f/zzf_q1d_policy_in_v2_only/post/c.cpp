#include "x.h"
int h(legacy::Y &y) { return y.v; }
int c2(legacy::Only2 &o) { return o.v; }
namespace acme {
struct Mine {};
}
acme::Mine gm;
