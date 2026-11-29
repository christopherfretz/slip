#include "dep/dep.h"
namespace legacy {
constexpr int caller() { return helper(); }
}
static_assert(legacy::caller() == 7);
