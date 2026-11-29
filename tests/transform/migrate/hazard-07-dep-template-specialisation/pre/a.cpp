#include "dep/dep.h"
namespace legacy {
struct Mine {};
template <>
struct Traits<Mine> {
  static constexpr int v = 7;
};
constexpr int g() { return Traits<Mine>::v; }
}
static_assert(legacy::g() == 7);
