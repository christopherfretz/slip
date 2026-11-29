#include "x.h"
int f(acme::Y &y) { return y.v; }
namespace acme {
struct Mine {};
}
acme::Mine gm;
