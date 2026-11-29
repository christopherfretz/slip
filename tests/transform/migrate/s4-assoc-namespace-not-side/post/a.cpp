#include "dep/dep.h"
namespace acme {
namespace sub {
struct Mine {};
}
} namespace legacy {
constexpr Stream &operator<<(Stream &s, const acme::sub::Mine &) {
  ++s.n;
  return s;
}
constexpr int caller() {
  Stream s;
  acme::sub::Mine m;
  s << m;
  return s.n;
}
}
static_assert(legacy::caller() == 1);
