#include "dep/dep.h"
namespace legacy {
namespace sub {
struct Mine {};
}
constexpr Stream &operator<<(Stream &s, const sub::Mine &) {
  ++s.n;
  return s;
}
constexpr int caller() {
  Stream s;
  sub::Mine m;
  s << m;
  return s.n;
}
}
static_assert(legacy::caller() == 1);
