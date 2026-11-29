#include "dep/dep.h"
namespace acme {
struct Mine {};
} namespace legacy {
template <>
struct Traits<acme::Mine> {
  static constexpr int v = 7;
};
} namespace acme {
constexpr int g() { return legacy::Traits<Mine>::v; }
}
static_assert(acme::g() == 7);
