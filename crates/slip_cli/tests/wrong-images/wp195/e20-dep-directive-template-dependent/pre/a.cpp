#include "dep/a.h"
constexpr int h(long) { return 1; }
namespace legacy { template <class T> constexpr int m(T t) { return h(t); } }
static_assert(legacy::m(0) == 1);
