#include "dep/planted.h"
namespace legacy {
struct Mine {
  int v;
};
constexpr bool operator==(Mine a, Mine b) { return a.v == b.v; }
constexpr bool eq() { return Mine{4} == Mine{4}; }
}
static_assert(legacy::eq());
