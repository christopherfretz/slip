#include "dep/traits.h"
namespace acme {
struct Mine {
  int x;
};
} namespace legacy {
template <>
struct Traits<acme::Mine> {
  static constexpr int id = 42;
};
}
static_assert(legacy::Traits<acme::Mine>::id == 42);
