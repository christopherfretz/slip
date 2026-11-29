#include "dep/dep.h"
namespace legacy {
using ext::helper;
} namespace acme {
constexpr int caller() { return helper(); }
}
static_assert(acme::caller() == 7);
