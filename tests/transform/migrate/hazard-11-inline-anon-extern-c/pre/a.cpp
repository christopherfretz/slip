#include "dep/dep.h"
namespace legacy {
inline namespace v1 {
constexpr int a = 1;
}
extern "C" int c_hook();
namespace {
constexpr int b = 2;
}
constexpr int sum() { return a + b; }
}
static_assert(legacy::sum() == 3);
inline int call_c() { return legacy::c_hook(); }
extern "C" int c_hook() { return 0; }
