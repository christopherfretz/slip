#include "x.h"
int g(acme::b::Y &y) { return y.v; }
int gt(acme::b::T &t) { return t.v; }
namespace acme {
struct Mine {};
}
acme::Mine gm;
