#include "dep/o.h"
namespace legacy {
constexpr int g() { return 2; }
}
constexpr int u() { return acme::v2::g(); }
constexpr bool zz_check_0 = u() == 1;
