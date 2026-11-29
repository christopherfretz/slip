#include "x.h"
namespace legacy {
template <class T> P(T, int) -> P<T>;
}
int u(legacy::Y &y) { legacy::P p(1, 2); return p.v + y.v + legacy::w(); }
namespace legacy {
struct Mine {};
}
legacy::Mine gm;
