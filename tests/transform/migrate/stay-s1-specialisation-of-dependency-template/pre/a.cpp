#include "dep/traits.h"
namespace legacy {
struct Mine {
  int x;
};
template <>
struct Traits<Mine> {
  static constexpr int id = 42;
};
}
static_assert(legacy::Traits<legacy::Mine>::id == 42);
