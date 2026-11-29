#include "x.h"
template <> int acme::f<int>() { return 1; }
int u(legacy::Y &y) { return y.v + acme::f<int>() + legacy::w(); }
namespace acme {
struct Mine {};
}
acme::Mine gm;
