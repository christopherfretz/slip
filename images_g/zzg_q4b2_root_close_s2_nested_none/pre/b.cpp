#include "x.h"
int g(legacy::Y &y) { return y.v + legacy::detail::W{}.v + legacy::detail::w2() + legacy::T{}.v; }
namespace legacy {
struct Mine {};
}
legacy::Mine gm;
