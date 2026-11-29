#include "x.h"
int f(legacy::detail::Y &y, legacy::A &a, legacy::B &b) { return y.v + a.v + b.v; }
namespace legacy {
struct Mine {};
}
legacy::Mine gm;
