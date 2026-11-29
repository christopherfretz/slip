#include "dep/dep.h"
namespace legacy {
struct M {
  unsigned long long v;
};
extern "C" int c_fn(int);
namespace literals {
constexpr M operator""_m(unsigned long long v) { return {v}; }
}
}
using namespace legacy::literals;
static_assert((5_m).v == 5);
inline int k() { return legacy::c_fn(1); }
extern "C" int c_fn(int x) { return x; }
