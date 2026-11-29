#include "dep/dep.h"
namespace acme {
constexpr int g() { return legacy::sub::dep + other::val; }
}
static_assert(acme::g() == 7);
