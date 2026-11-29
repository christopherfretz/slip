#include "dep/dep.h"
namespace legacy {
namespace detail {
constexpr int X = 10;
}
namespace D = detail;
constexpr int g() { return D::X + D::Y; }
}
static_assert(legacy::g() == 11);
