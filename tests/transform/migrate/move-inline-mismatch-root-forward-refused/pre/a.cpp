#include "dep/acme.h"
inline namespace legacy {
constexpr int f() { return 1; }
}
static_assert(legacy::f() == 1);
