#include "x.h"
template <> int legacy::f<int>() { return 1; }
int u(acme::Y &y) { return y.v + legacy::f<int>() + legacy::w(); }
namespace acme {
struct Mine {};
}
acme::Mine gm;
