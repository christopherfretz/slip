#include "dep/o.h"
namespace acme {
constexpr int g() { return 2; }
}
constexpr int v() { return ::acme::g(); }
static_assert(v() == 1);
