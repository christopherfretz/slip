#include "dep/dep.h"
namespace legacy {
constexpr int g() { return legacy::sub::dep + other::val; }
}
static_assert(legacy::g() == 7);
