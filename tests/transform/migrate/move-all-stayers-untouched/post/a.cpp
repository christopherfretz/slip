#include "stay.h"
namespace acme {
constexpr int m() { return 2; }
}
static_assert(legacy::s() == 1);
static_assert(acme::m() == 2);
