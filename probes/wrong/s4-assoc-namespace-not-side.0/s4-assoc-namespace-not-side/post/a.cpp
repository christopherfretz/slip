#include "dep/dep.h"
namespace acme {
namespace sub {
struct Mine {};
}
constexpr legacy::Stream &operator<<(legacy::Stream &s, const acme::sub::Mine &) {
  ++s.n;
  return s;
}
} namespace legacy {
constexpr int caller() {
  Stream s;
  acme::sub::Mine m;
  s << m;
  return s.n;
}
}
static_assert(legacy::caller() == 1);
