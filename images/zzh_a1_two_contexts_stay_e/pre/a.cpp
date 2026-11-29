#include "x.h"
int f(legacy::detail::D &d, legacy::detail::E &e, legacy::A &a, legacy::Z &z) { return d.v + e.v + a.v + z.v; }
namespace legacy {
struct Mine {};
}
legacy::Mine gm;
