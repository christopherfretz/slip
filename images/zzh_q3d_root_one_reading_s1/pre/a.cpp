#include "dep/d.h"
#include "x.h"
int f(legacy::detail::Y &y, legacy::detail::Q &q) { return y.v + q.v + legacy::detail::w(); }
namespace legacy {
struct Mine {};
}
legacy::Mine gm;
