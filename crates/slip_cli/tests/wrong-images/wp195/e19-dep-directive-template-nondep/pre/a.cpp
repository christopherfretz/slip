#include "dep/a.h"
constexpr int h(long) { return 1; }
namespace legacy { template <class T> constexpr int m(T) { return h(1); } }
static_assert(legacy::m(0) == 1);
