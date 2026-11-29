#include "dep/dep.h"
namespace legacy {
namespace x {
constexpr int Mine = 2;
}
}
constexpr int g() { return legacy::x::Dep + legacy::x::Mine; }
static_assert(g() == 3);
