#include "x.h"
namespace acme {
template <class T> P(T, int) -> P<T>;
}
int u(legacy::Y &y) { acme::P p(1, 2); return p.v + y.v + legacy::w(); }
namespace acme {
struct Mine {};
}
acme::Mine gm;
