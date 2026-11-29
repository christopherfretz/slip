#include "dep/dep.h"
namespace acme {
constexpr int g() { return ::legacy::dep; }
}
static_assert(acme::g() == 1);
