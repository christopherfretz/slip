constexpr int helper() { return 1; }
namespace acme {
constexpr int helper() { return 2; }
}
#include "dep/acme_user.h"
static_assert(acme::dep_user() == 1);
