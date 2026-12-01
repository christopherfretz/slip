#include "dep/acme.h"
namespace legacy {
constexpr int f() { return 1; }
}
static_assert(legacy::f() == 1);
