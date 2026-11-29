#include "dep/other_acme.h"
namespace legacy {
constexpr int X = 1;
}
namespace other {
constexpr int g() { return legacy::X; }
static_assert(g() == 1);
}
