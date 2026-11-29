#include "x.h"
int g(legacy::Y &y) { return y.v + legacy::detail::W{}.v + legacy::detail::w2() + acme::T{}.v; }
namespace acme {
struct Mine {};
}
acme::Mine gm;
