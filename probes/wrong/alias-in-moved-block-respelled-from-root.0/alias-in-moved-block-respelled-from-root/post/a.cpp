#include "dep/dep.h"
namespace acme {
namespace detail {
constexpr int X = 10;
}
namespace D = detail;
constexpr int g() { return D::X + D::Y; }
}
static_assert(acme::g() == 11);
