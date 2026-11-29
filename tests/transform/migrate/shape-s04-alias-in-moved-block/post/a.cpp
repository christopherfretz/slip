#include "dep/dep.h"
namespace acme {
namespace detail {
constexpr int X = 10;
}
namespace D = legacy::detail;
constexpr int g() { return acme::detail::X + D::Y; }
}
static_assert(acme::g() == 11);
