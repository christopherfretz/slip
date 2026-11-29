#include "dep/dep.h"
#define PASTE(A, B) A##B
namespace acme {
constexpr int g() { return PASTE(dep, _val); }
}
static_assert(acme::g() == 7);
