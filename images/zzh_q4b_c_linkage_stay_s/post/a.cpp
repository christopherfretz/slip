#include "x.h"
int f(legacy::S &s, acme::Z &z) { return s.g() + z.v; }
namespace acme {
struct Mine {};
}
acme::Mine gm;
