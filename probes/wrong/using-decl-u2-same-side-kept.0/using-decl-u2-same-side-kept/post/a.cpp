#include "dep/dep.h"
namespace acme {
using ext::helper;
constexpr int caller() { return ext::helper(); }
}
static_assert(acme::caller() == 7);
