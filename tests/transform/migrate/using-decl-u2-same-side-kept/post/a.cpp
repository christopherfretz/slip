#include "dep/dep.h"
namespace acme {
using ext::helper;
constexpr int caller() { return helper(); }
}
static_assert(acme::caller() == 7);
