#include "dep/dep.h"
namespace acme {
constexpr int caller() { return helper(); }
}
static_assert(acme::caller() == 7);
