#include "x.h"
int g(acme::v2::Y &y) { return y.v; }
int gt(legacy::T &t) { return t.v; }
namespace acme {
struct Mine {};
}
acme::Mine gm;
