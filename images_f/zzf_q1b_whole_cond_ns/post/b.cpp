#include "x.h"
int g(acme::v2::Y &y) { return y.v; }
int gs(legacy::S &s) { return s.v; }
namespace acme {
struct Mine {};
}
acme::Mine gm;
