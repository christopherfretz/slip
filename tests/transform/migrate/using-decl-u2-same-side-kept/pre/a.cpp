#include "dep/dep.h"
namespace legacy {
using ext::helper;
constexpr int caller() { return helper(); }
}
static_assert(legacy::caller() == 7);
