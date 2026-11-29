#include "x.h"
int g(legacy::b::Y &y) { return y.v; }
int gt(legacy::b::T &t) { return t.v; }
namespace acme {
struct Mine {};
}
acme::Mine gm;
