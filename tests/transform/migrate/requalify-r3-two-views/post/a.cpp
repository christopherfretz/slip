#include "dep/dep.h"
namespace acme {
namespace x {
constexpr int Mine = 2;
}
}
constexpr int g() { return legacy::x::Dep + acme::x::Mine; }
static_assert(g() == 3);
