#include "dep/dep.h"
namespace acme {
using acme::helper;
constexpr int caller() { return helper(); }
}
static_assert(acme::caller() == 7);
