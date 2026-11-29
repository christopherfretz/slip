#include "x.h"
extern "C" int cf() { return 0; }
int f(acme::S &s, legacy::Z &z) { return s.g() + z.v; }
namespace acme {
struct Mine {};
}
acme::Mine gm;
