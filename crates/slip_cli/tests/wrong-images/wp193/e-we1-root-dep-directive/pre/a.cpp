#include "dep/o.h"
namespace legacy {
constexpr int g() { return 2; }
}
constexpr int v() { return ::acme::g(); }
static_assert(v() == 1);
