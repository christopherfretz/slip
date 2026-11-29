#include "dep/dep.h"
namespace acme {
struct M {
  unsigned long long v;
};
} namespace legacy {
extern "C" int c_fn(int);
} namespace acme {
namespace literals {
constexpr M operator""_m(unsigned long long v) { return {v}; }
}
}
using namespace legacy::literals;
static_assert((5_m).v == 5);
inline int k() { return legacy::c_fn(1); }
extern "C" int c_fn(int x) { return x; }
