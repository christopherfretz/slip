#include "dep/dep.h"
namespace legacy {
struct Mine {
  int v;
};
constexpr bool operator==(Mine a, Mine b) { return a.v == b.v; }
constexpr bool g() { return Mine{1} == Mine{1}; }
}
static_assert(legacy::g());
