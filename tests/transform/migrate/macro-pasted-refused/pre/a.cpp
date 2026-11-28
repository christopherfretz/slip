#include "dep/dep.h"
#define PASTE(A, B) A##B
namespace legacy {
constexpr int g() { return PASTE(dep, _val); }
}
static_assert(legacy::g() == 7);
