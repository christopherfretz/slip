#include "cfg.h"
#include "x.h"
int g(legacy::v2::Y &y) { return y.v + legacy::v2::w(); }
int ga(legacy::A &a) { return a.v; }
namespace acme {
struct Mine {};
}
acme::Mine gm;
