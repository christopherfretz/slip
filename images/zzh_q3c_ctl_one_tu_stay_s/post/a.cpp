#include "x.h"
int f(legacy::S &s, acme::M &m) { return s.v + m.v + acme::detail::D{}.v; }
namespace acme {
struct Mine {};
}
acme::Mine gm;
