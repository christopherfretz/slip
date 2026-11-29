#include "dep/dep.h"
namespace legacy {
constexpr int g() { return dep; }
}
static_assert(legacy::g() == 1);
