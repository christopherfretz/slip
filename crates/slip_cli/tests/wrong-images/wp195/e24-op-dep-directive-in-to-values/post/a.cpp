#include "dep/g.h"
#include "dep/a.h"
namespace acme { constexpr bool k() { return G{1} == 1; } }
constexpr bool zz_check_0 = acme::k();
