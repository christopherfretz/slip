#include "dep/dep.h"
namespace acme {
inline namespace v1 {
constexpr int a = 1;
}
} namespace legacy {
extern "C" int c_hook();
} namespace acme {
namespace {
constexpr int b = 2;
}
constexpr int sum() { return a + b; }
}
static_assert(acme::sum() == 3);
inline int call_c() { return legacy::c_hook(); }
extern "C" int c_hook() { return 0; }
