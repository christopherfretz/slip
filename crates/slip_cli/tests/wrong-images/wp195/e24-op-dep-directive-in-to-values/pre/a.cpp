#include "dep/g.h"
#include "dep/a.h"
namespace legacy { constexpr bool k() { return G{1} == 1; } }
constexpr bool zz_check_0 = legacy::k();
